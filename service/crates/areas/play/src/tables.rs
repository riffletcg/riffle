//! Tables, invitations, the draft at a table, and results.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_core_lists::format::Packs;
use riffle_service_consented::MATCH_RESULT;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::{Body, InPath, bounded};
use riffle_service_kernel::{Actor, Problem, Result, UserId};
use riffle_service_notifications::{Notice, kinds};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::Play;
use crate::draft::{self, Dealt, MOST_PER_PACK};

/// How many seats a table has.
const SEATS: std::ops::RangeInclusive<u32> = 2..=8;
/// How many packs each seat of a draft opens.
const PACKS: std::ops::RangeInclusive<u32> = 1..=6;
/// The most cards a cube holds: more than the largest cubes people draft, of about 720.
const MOST_CUBE: u32 = 1000;
/// The most letters a cube's card is named by.
const MOST_ITEM_ID: usize = 200;
/// The most letters a game is named by.
const MOST_GAME_ID: usize = 64;
/// The most games a player says they won or lost at one table.
const MOST_GAMES: i32 = 100;

/// A table to open, and for a draft the cube it is dealt from.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewTable {
    /// The game played at the table, as the catalog names it.
    #[schema(max_length = 64)]
    pub game_id: String,
    /// `match` or `draft`.
    pub kind: String,
    /// How many seats, two to eight.
    #[schema(minimum = 2, maximum = 8)]
    pub seats: i32,
    /// For a draft: the items of the cube, each card once, a thousand at most.
    #[serde(default)]
    #[schema(max_items = 1000)]
    pub cube: Vec<String>,
    /// For a draft: how many packs each seat opens, one to six. The default is three.
    #[serde(default)]
    #[schema(minimum = 1, maximum = 6)]
    pub packs: Option<i32>,
    /// For a draft: how a pack is made from the cube, as the `packs` part of the cube's
    /// format document: named sheets of the cube's items, slots that draw from them by
    /// weight, and vouchers. A sheet names its cards by `items`; one chosen by a search is
    /// resolved to its items before the table is opened. Without a recipe, every pack is
    /// drawn from one sheet of the whole cube, as many cards as the cube allows, fifteen at
    /// most.
    #[serde(default)]
    #[schema(value_type = Option<Object>)]
    pub recipe: Option<Value>,
    /// For a draft: how long one pick may wait, in seconds, before a bot takes the seat of
    /// whoever has not made it. The default is a day.
    #[serde(default)]
    #[schema(minimum = 1)]
    pub pick_seconds: Option<i32>,
}

/// A table as whoever is at it sees it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = PlayTable)]
pub struct TableView {
    /// The table's id.
    pub table_id: Uuid,
    /// Who opened the table, in the first seat.
    pub host_id: Uuid,
    /// The game played at the table.
    pub game_id: String,
    /// `match` or `draft`.
    pub kind: String,
    /// How many seats the table has.
    pub seats: i32,
    /// `open` while people take seats, `playing` once the host starts it, and `done` once a
    /// draft's last pick is made.
    pub state: String,
    /// When the table was opened.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    /// The seats taken, by seat.
    pub players: Vec<PlayerView>,
    /// Who was invited, in the order they were.
    pub invited: Vec<Uuid>,
    /// The results the players recorded.
    pub results: Vec<Reported>,
}

/// A seat and who has it: a person, or a bot where `user_id` is empty. A person whose seat
/// a bot took for keeping a draft waiting is `dropped`.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = PlaySeat)]
pub struct PlayerView {
    /// The seat's place at the table, from zero.
    pub seat: i32,
    /// Who sits there; empty for a bot.
    pub user_id: Option<Uuid>,
    /// Whether a bot took the seat from its person for keeping a draft waiting.
    pub dropped: bool,
}

/// A result a player recorded.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Reported {
    /// Who recorded it. It is ignored when a result is sent: a result is always the
    /// sender's.
    #[serde(default)]
    pub user_id: Option<Uuid>,
    /// `win`, `loss`, or `draw`.
    pub result: String,
    /// The games the player won, up to a hundred.
    #[schema(minimum = 0, maximum = 100)]
    pub games_won: i32,
    /// The games the player lost, up to a hundred.
    #[schema(minimum = 0, maximum = 100)]
    pub games_lost: i32,
}

/// The draft as it stands for the reader's seat.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct DraftView {
    /// The reader's seat.
    pub seat: i32,
    /// The items the seat has taken.
    pub pool: Vec<String>,
    /// The pack waiting for the seat's pick, if one is.
    pub pack: Option<Vec<String>>,
    /// The round of the waiting pack, from zero.
    pub round: Option<u32>,
    /// The pick in the round the waiting pack is for, from zero.
    pub pick: Option<u32>,
    /// Whether every pick has been made.
    pub done: bool,
}

/// A card to take from the pack in hand.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Pick {
    /// The card, as the cube names it.
    pub item: String,
}

/// The table, if the actor is at it.
async fn view(tx: &mut PgConnection, table_id: Uuid) -> Result<TableView> {
    let table = sqlx::query!(
        "SELECT table_id, host_id, game_id, kind, seats, state, created_at FROM play_tables WHERE table_id = $1",
        table_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::not_found)?;
    let players = sqlx::query_as!(
        PlayerView,
        r#"SELECT seat, user_id, dropped_at IS NOT NULL AS "dropped!" FROM players WHERE table_id = $1 ORDER BY seat"#,
        table_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let invited = sqlx::query_scalar!(
        "SELECT invitee_id FROM invitations WHERE table_id = $1 ORDER BY invited_at",
        table_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let results = sqlx::query_as!(
        Reported,
        r#"SELECT user_id AS "user_id?", result, games_won, games_lost FROM results WHERE table_id = $1 ORDER BY user_id"#,
        table_id
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(TableView {
        table_id: table.table_id,
        host_id: table.host_id,
        game_id: table.game_id,
        kind: table.kind,
        seats: table.seats,
        state: table.state,
        created_at: table.created_at,
        players,
        invited,
        results,
    })
}

/// A new table's shape, checked before anything is counted with its numbers: for a draft,
/// what it is dealt from.
fn shape(new: &NewTable) -> Result<Option<Dealt>> {
    let table_invalid = || {
        Problem::invalid(
            "play.table_invalid",
            "A table is a match or a draft of two to eight seats, each seat opening one to six packs.",
        )
    };
    let seats = u32::try_from(new.seats)
        .ok()
        .filter(|seats| SEATS.contains(seats))
        .ok_or_else(table_invalid)?;
    match new.kind.as_str() {
        "match" => return Ok(None),
        "draft" => {}
        _ => return Err(table_invalid()),
    }
    let packs = u32::try_from(new.packs.unwrap_or(3))
        .ok()
        .filter(|packs| PACKS.contains(packs))
        .ok_or_else(table_invalid)?;
    if new.pick_seconds.is_some_and(|seconds| seconds < 1) {
        return Err(Problem::invalid(
            "play.timer_invalid",
            "A pick may wait a second or more.",
        ));
    }
    let unusable = || {
        Problem::invalid(
            "play.cube_unusable",
            "The cube must hold each card once and enough cards for every pack.",
        )
        .with("most", MOST_CUBE)
    };
    let cube = u32::try_from(new.cube.len())
        .ok()
        .filter(|cube| *cube <= MOST_CUBE)
        .ok_or_else(unusable)?;
    let distinct: BTreeSet<&String> = new.cube.iter().collect();
    let named = new
        .cube
        .iter()
        .all(|item| !item.is_empty() && item.chars().count() <= MOST_ITEM_ID);
    if !named || distinct.len() != new.cube.len() {
        return Err(unusable());
    }
    let format = new.recipe.as_ref().map(read_recipe).transpose()?;
    // Two to eight seats of one to six packs: the product is small, and never zero.
    let pack_size = (cube / (seats * packs)).min(MOST_PER_PACK);
    let recipe = draft::recipe(&new.cube, format.as_ref(), pack_size).map_err(refused_invalid)?;
    if recipe.pack_size() == 0 {
        return Err(unusable());
    }
    let dealt = Dealt {
        seed: 0,
        seats,
        packs,
        recipe,
        bots: BTreeSet::new(),
        picks: BTreeMap::new(),
    };
    draft::pod(&dealt).map_err(refused_invalid)?;
    Ok(Some(dealt))
}

/// A recipe as the core's format grammar reads it.
fn read_recipe(recipe: &Value) -> Result<Packs> {
    Packs::deserialize(recipe).map_err(|error| {
        Problem::invalid(
            "play.recipe_invalid",
            "The recipe is not the packs part of a format document.",
        )
        .with("error", error.to_string())
    })
}

/// The engine's refusal of a draft, as the problem the reader is answered with: its code
/// and its values, which a client words in its own language.
fn refused(status: StatusCode, problem: &riffle_engine::Problem) -> Problem {
    let title = "The draft cannot be dealt as the table asks.";
    let answered = Problem::new(status, problem.code, title);
    (problem.params.iter()).fold(answered, |answered, (name, value)| {
        answered.with(name, value.clone())
    })
}

/// A new table's draft that the engine refuses: the request asks for what cannot be dealt.
fn refused_invalid(problem: riffle_engine::Problem) -> Problem {
    refused(StatusCode::UNPROCESSABLE_ENTITY, &problem)
}

/// A number as the other side holds it: a column's value read into the area's own type, or
/// the reverse. Every number the area keeps was checked to fit before it was kept, so one
/// that does not fit is the service's own fault.
fn fitted<T, U>(value: T) -> Result<U>
where
    U: TryFrom<T>,
    U::Error: std::fmt::Display,
{
    U::try_from(value).map_err(Problem::internal)
}

/// Open a table, with its host in the first seat. A draft's cube must fill every pack.
#[utoipa::path(post, path = "/tables", tag = "play", params(Key), request_body = NewTable,
    responses((status = 201, body = TableView)))]
pub(crate) async fn create_table(
    State(area): State<Play>,
    actor: Actor,
    key: Key,
    Body(new): Body<NewTable>,
) -> Result<Response> {
    let game = bounded("game_id", &new.game_id, MOST_GAME_ID)?.to_owned();
    let draft = shape(&new)?;
    let user = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let made = once(&mut tx, &actor, &key, new, StatusCode::CREATED, move |tx, new| {
        Box::pin(async move {
        let table_id = Uuid::now_v7();
        sqlx::query!(
            "INSERT INTO play_tables (table_id, host_id, game_id, kind, seats) VALUES ($1, $2, $3, $4, $5)",
            table_id,
            user.0,
            game,
            new.kind,
            new.seats
        )
        .execute(&mut **tx)
        .await?;
        sqlx::query!(
            "INSERT INTO players (table_id, seat, user_id) VALUES ($1, 0, $2)",
            table_id,
            user.0
        )
        .execute(&mut **tx)
        .await?;
        if let Some(dealt) = &draft {
            let seed = i64::from_le_bytes(
                Uuid::new_v4().as_bytes()[..8]
                    .try_into()
                    .expect("eight bytes"),
            );
            sqlx::query!(
                "INSERT INTO drafts (table_id, seed, packs, pack_size, cube, recipe, pick_seconds) \
                 VALUES ($1, $2, $3, $4, $5, $6, coalesce($7, 86400))",
                table_id,
                seed,
                fitted::<_, i32>(dealt.packs)?,
                fitted::<_, i32>(dealt.recipe.pack_size())?,
                &new.cube,
                new.recipe,
                new.pick_seconds
            )
            .execute(&mut **tx)
            .await?;
        }
        view(tx, table_id).await
    })})
    .await?;
    tx.commit().await?;
    Ok(made)
}

/// A table the reader is at.
#[utoipa::path(get, path = "/tables/{table_id}", tag = "play",
    params(("table_id" = Uuid, Path, description = "The table.")), responses((status = 200, body = TableView)))]
pub(crate) async fn read_table(
    State(area): State<Play>,
    actor: Actor,
    InPath(table_id): InPath<Uuid>,
) -> Result<Json<TableView>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    Ok(Json(view(&mut tx, table_id).await?))
}

/// Invite someone to an open table the reader hosts. They are told.
#[utoipa::path(put, path = "/tables/{table_id}/invitations/{user_id}", tag = "play",
    params(("table_id" = Uuid, Path, description = "The table."), ("user_id" = Uuid, Path, description = "Who is invited."), Key),
    responses((status = 204)))]
pub(crate) async fn invite(
    State(area): State<Play>,
    actor: Actor,
    key: Key,
    InPath((table_id, invitee)): InPath<(Uuid, Uuid)>,
) -> Result<Response> {
    let user = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let invited = once(&mut tx, &actor, &key, (), StatusCode::NO_CONTENT, move |tx, ()| {
        Box::pin(async move {
        let table = view(tx, table_id).await?;
        if table.host_id != user.0 || table.state != "open" {
            return Err(Problem::forbidden());
        }
        sqlx::query!(
            "INSERT INTO invitations (table_id, invitee_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
            table_id,
            invitee
        )
        .execute(&mut **tx)
        .await?;
        let notice = Notice {
            kind: &kinds::TABLE_INVITED,
            payload: json!({ "table_id": table_id, "game_id": table.game_id, "kind": table.kind }),
        };
        riffle_service_notifications::notice(tx, UserId(invitee), &notice).await
    })})
    .await?;
    tx.commit().await?;
    Ok(invited)
}

/// Take the next free seat at an open table one was invited to.
#[utoipa::path(post, path = "/tables/{table_id}/seats", tag = "play",
    params(("table_id" = Uuid, Path, description = "The table."), Key), responses((status = 200, body = TableView)))]
pub(crate) async fn take_seat(
    State(area): State<Play>,
    actor: Actor,
    key: Key,
    InPath(table_id): InPath<Uuid>,
) -> Result<Response> {
    let user = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let seated = once(&mut tx, &actor, &key, (), StatusCode::OK, move |tx, ()| {
        Box::pin(async move {
            let table = view(tx, table_id).await?;
            let seated = table
                .players
                .iter()
                .any(|player| player.user_id == Some(user.0));
            if !seated {
                let free = (0..table.seats)
                    .find(|seat| table.players.iter().all(|player| player.seat != *seat));
                let (Some(seat), true, true) =
                    (free, table.invited.contains(&user.0), table.state == "open")
                else {
                    return Err(Problem::conflict(
                        "play.no_seat",
                        "There is no seat for you at this table.",
                    ));
                };
                sqlx::query!(
                    "INSERT INTO players (table_id, seat, user_id) VALUES ($1, $2, $3)",
                    table_id,
                    seat,
                    user.0
                )
                .execute(&mut **tx)
                .await?;
            }
            view(tx, table_id).await
        })
    })
    .await?;
    tx.commit().await?;
    Ok(seated)
}

/// Start a table the reader hosts: a bot takes every seat nobody has, and a draft's timer
/// starts.
#[utoipa::path(post, path = "/tables/{table_id}/start", tag = "play",
    params(("table_id" = Uuid, Path, description = "The table."), Key), responses((status = 200, body = TableView)))]
pub(crate) async fn start(
    State(area): State<Play>,
    actor: Actor,
    key: Key,
    InPath(table_id): InPath<Uuid>,
) -> Result<Response> {
    let user = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let started = once(&mut tx, &actor, &key, (), StatusCode::OK, move |tx, ()| {
        Box::pin(async move {
        let table = view(tx, table_id).await?;
        if table.host_id != user.0 {
            return Err(Problem::forbidden());
        }
        if table.state != "open" {
            return Err(Problem::conflict("play.started", "The table has started."));
        }
        sqlx::query!(
            "INSERT INTO players (table_id, seat) SELECT $1, seat FROM generate_series(0, $2 - 1) AS seat \
             ON CONFLICT DO NOTHING",
            table_id,
            table.seats
        )
        .execute(&mut **tx)
        .await?;
        sqlx::query!(
            "UPDATE play_tables SET state = 'playing', started_at = now() WHERE table_id = $1",
            table_id
        )
        .execute(&mut **tx)
        .await?;
        view(tx, table_id).await
    })})
    .await?;
    tx.commit().await?;
    Ok(started)
}

/// The draft at a started table, its cube, and the reader's seat in it. A bot first takes
/// the seat of anyone who kept the draft waiting longer than its timer.
pub(crate) async fn dealt(
    tx: &mut PgConnection,
    user: UserId,
    table_id: Uuid,
) -> Result<(Dealt, Vec<String>, usize)> {
    sqlx::query!("SELECT drop_late($1)", table_id)
        .execute(&mut *tx)
        .await?;
    let table = view(tx, table_id).await?;
    let seat = table
        .players
        .iter()
        .find(|player| player.user_id == Some(user.0))
        .map(|player| fitted(player.seat))
        .transpose()?;
    let draft = sqlx::query!(
        "SELECT seed, packs, pack_size, cube, recipe FROM drafts WHERE table_id = $1",
        table_id
    )
    .fetch_optional(&mut *tx)
    .await?;
    let (Some(seat), Some(draft), "playing" | "done") = (seat, draft, table.state.as_str()) else {
        return Err(Problem::not_found());
    };
    let picks = sqlx::query!(
        "SELECT seat, round, pick, item FROM picks WHERE table_id = $1",
        table_id
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|pick| {
        let at = (fitted(pick.seat)?, fitted(pick.round)?, fitted(pick.pick)?);
        Ok((at, fitted(pick.item)?))
    })
    .collect::<Result<_>>()?;
    let bots = table
        .players
        .iter()
        .filter(|player| player.user_id.is_none() || player.dropped)
        .map(|player| fitted(player.seat))
        .collect::<Result<_>>()?;
    // The recipe was checked before it was kept, so one that no longer reads or deals is
    // the service's own fault.
    let format = draft.recipe.as_ref().map(read_recipe).transpose()?;
    let recipe = draft::recipe(&draft.cube, format.as_ref(), fitted(draft.pack_size)?)
        .map_err(Problem::internal)?;
    let dealt = Dealt {
        seed: draft.seed,
        seats: fitted(table.seats)?,
        packs: fitted(draft.packs)?,
        recipe,
        bots,
        picks,
    };
    Ok((dealt, draft.cube, seat))
}

/// Where a draft stands for a seat. A draft that cannot be dealt again from what was kept,
/// such as one with a recorded pick its pack did not hold, is answered with the engine's
/// reason, as a conflict with the table's state.
fn standing(dealt: &Dealt, seat: usize) -> Result<draft::Standing> {
    draft::standing(dealt, seat).map_err(|problem| refused(StatusCode::CONFLICT, &problem))
}

/// The draft as it stands for a seat, its items named as the cube names them.
pub(crate) fn shown(dealt: &Dealt, cube: &[String], seat: usize) -> Result<DraftView> {
    let standing = standing(dealt, seat)?;
    let named = |items: &[u32]| -> Result<Vec<String>> {
        items
            .iter()
            .map(|item| {
                cube.get(fitted::<_, usize>(*item)?)
                    .cloned()
                    .ok_or_else(|| Problem::internal("a pick names no card of the cube"))
            })
            .collect()
    };
    let (round, pick, pack) = match &standing.waiting {
        Some((round, pick, pack)) => (Some(*round), Some(*pick), Some(named(pack)?)),
        None => (None, None, None),
    };
    Ok(DraftView {
        seat: fitted(seat)?,
        pool: named(&standing.pool)?,
        pack,
        round,
        pick,
        done: standing.done,
    })
}

/// The draft as it stands for the reader's seat.
#[utoipa::path(get, path = "/tables/{table_id}/draft", tag = "play",
    params(("table_id" = Uuid, Path, description = "The table.")), responses((status = 200, body = DraftView)))]
pub(crate) async fn read_draft(
    State(area): State<Play>,
    actor: Actor,
    InPath(table_id): InPath<Uuid>,
) -> Result<Json<DraftView>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let (dealt, cube, seat) = dealt(&mut tx, actor.user, table_id).await?;
    let view = shown(&dealt, &cube, seat)?;
    tx.commit().await?;
    Ok(Json(view))
}

/// Take a card from the pack waiting for the reader's seat.
#[utoipa::path(post, path = "/tables/{table_id}/draft/picks", tag = "play",
    params(("table_id" = Uuid, Path, description = "The table."), Key), request_body = Pick,
    responses((status = 200, body = DraftView)))]
pub(crate) async fn pick(
    State(area): State<Play>,
    actor: Actor,
    key: Key,
    InPath(table_id): InPath<Uuid>,
    Body(chosen): Body<Pick>,
) -> Result<Response> {
    let user = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let picked = once(
        &mut tx,
        &actor,
        &key,
        chosen,
        StatusCode::OK,
        move |tx, chosen| {
            Box::pin(async move {
                let (mut dealt, cube, seat) = dealt(tx, user, table_id).await?;
                let standing = standing(&dealt, seat)?;
                let item = cube
                    .iter()
                    .position(|item| *item == chosen.item)
                    .map(fitted)
                    .transpose()?;
                let (Some((round, pick, pack)), Some(item)) = (standing.waiting, item) else {
                    return Err(Problem::conflict(
                        "play.not_your_pick",
                        "No pack is waiting for you.",
                    ));
                };
                if !pack.contains(&item) {
                    return Err(Problem::invalid(
                        "play.not_in_pack",
                        "That card is not in the pack.",
                    ));
                }
                sqlx::query!(
                "INSERT INTO picks (table_id, seat, round, pick, item) VALUES ($1, $2, $3, $4, $5)",
                table_id,
                fitted::<_, i32>(seat)?,
                fitted::<_, i32>(round)?,
                fitted::<_, i32>(pick)?,
                fitted::<_, i32>(item)?
            )
            .execute(&mut **tx)
            .await?;
                dealt.picks.insert((seat, round, pick), item);
                let view = shown(&dealt, &cube, seat)?;
                if view.done {
                    sqlx::query!("SELECT finish($1)", table_id)
                        .execute(&mut **tx)
                        .await?;
                }
                Ok(view)
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(picked)
}

/// Record the reader's result at a table they sit at.
#[utoipa::path(put, path = "/tables/{table_id}/result", tag = "play",
    params(("table_id" = Uuid, Path, description = "The table."), Key), request_body = Reported,
    responses((status = 204)))]
pub(crate) async fn report(
    State(area): State<Play>,
    actor: Actor,
    key: Key,
    InPath(table_id): InPath<Uuid>,
    Body(reported): Body<Reported>,
) -> Result<Response> {
    let games = 0..=MOST_GAMES;
    let well_formed = matches!(reported.result.as_str(), "win" | "loss" | "draw")
        && games.contains(&reported.games_won)
        && games.contains(&reported.games_lost);
    if !well_formed {
        return Err(Problem::invalid(
            "play.result_invalid",
            "A result is a win, a loss, or a draw, with the games won and lost.",
        )
        .with("most", MOST_GAMES));
    }
    let (user, feed) = (actor.user, area.inner.feed.clone());
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let recorded = once(&mut tx, &actor, &key, reported, StatusCode::NO_CONTENT, move |tx, reported| {
        Box::pin(async move {
        let table = view(tx, table_id).await?;
        if !table
            .players
            .iter()
            .any(|player| player.user_id == Some(user.0))
        {
            return Err(Problem::not_found());
        }
        sqlx::query!(
            "INSERT INTO results (table_id, user_id, result, games_won, games_lost) VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (table_id, user_id) DO UPDATE SET result = EXCLUDED.result, games_won = EXCLUDED.games_won, \
             games_lost = EXCLUDED.games_lost, reported_at = now()",
            table_id,
            user.0,
            reported.result,
            reported.games_won,
            reported.games_lost
        )
        .execute(&mut **tx)
        .await?;
        if let Some(feed) = &feed {
            let shared = json!({
                "game_id": table.game_id,
                "kind": table.kind,
                "seats": table.seats,
                "result": reported.result,
                "games_won": reported.games_won,
                "games_lost": reported.games_lost,
            });
            feed.share(tx, &MATCH_RESULT, user, &shared).await?;
        }
        Ok(())
    })})
    .await?;
    tx.commit().await?;
    Ok(recorded)
}
