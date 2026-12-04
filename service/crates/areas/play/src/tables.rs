//! Tables, invitations, the draft at a table, and results.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use riffle_service_consented::MATCH_RESULT;
use riffle_service_kernel::request::{Body, InPath};
use riffle_service_kernel::{Actor, Problem, Result, UserId};
use riffle_service_notifications::Notice;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::draft::{self, Dealt, MOST_PER_PACK};
use crate::{INVITED, Play};

/// A table to open, and for a draft the cube it is dealt from.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewTable {
    pub game_id: String,
    /// `match` or `draft`.
    pub kind: String,
    /// How many seats, two to eight.
    pub seats: i32,
    /// For a draft: the items of the cube, each card once.
    #[serde(default)]
    pub cube: Vec<String>,
    /// For a draft: how many packs each seat opens. The default is three.
    #[serde(default)]
    pub packs: Option<i32>,
    /// For a draft: how long one pick may wait, in seconds, before a bot takes the seat of
    /// whoever has not made it. The default is a day.
    #[serde(default)]
    pub pick_seconds: Option<i32>,
}

/// A table as whoever is at it sees it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = PlayTable)]
pub struct TableView {
    pub table_id: Uuid,
    pub host_id: Uuid,
    pub game_id: String,
    pub kind: String,
    pub seats: i32,
    pub state: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub players: Vec<PlayerView>,
    pub invited: Vec<Uuid>,
    pub results: Vec<Reported>,
}

/// A seat and who has it: a person, or a bot where `user_id` is empty. A person whose seat
/// a bot took for keeping a draft waiting is `dropped`.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = PlaySeat)]
pub struct PlayerView {
    pub seat: i32,
    pub user_id: Option<Uuid>,
    pub dropped: bool,
}

/// A result a player recorded.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Reported {
    #[serde(default)]
    pub user_id: Option<Uuid>,
    /// `win`, `loss`, or `draw`.
    pub result: String,
    pub games_won: i32,
    pub games_lost: i32,
}

/// The draft as it stands for the reader's seat.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct DraftView {
    pub seat: i32,
    /// The items the seat has taken.
    pub pool: Vec<String>,
    /// The pack waiting for the seat's pick, if one is.
    pub pack: Option<Vec<String>>,
    pub round: Option<u32>,
    pub pick: Option<u32>,
    pub done: bool,
}

/// A card to take from the pack in hand.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Pick {
    pub item: String,
}

/// A statement's result, with a failed check read as the request's fault.
fn checked<T>(done: sqlx::Result<T>, code: &str, title: &str) -> Result<T> {
    match done {
        Err(sqlx::Error::Database(error)) if error.code().as_deref() == Some("23514") => {
            Err(Problem::invalid(code, title))
        }
        done => Ok(done?),
    }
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

/// Open a table, with its host in the first seat. A draft's cube must fill every pack.
#[utoipa::path(post, path = "/tables", tag = "play", request_body = NewTable, responses((status = 201, body = TableView)))]
pub(crate) async fn create_table(
    State(area): State<Play>,
    actor: Actor,
    Body(new): Body<NewTable>,
) -> Result<(StatusCode, Json<TableView>)> {
    let packs = new.packs.unwrap_or(3);
    let draft = new.kind == "draft";
    let pack_size = if draft && packs > 0 && new.seats > 0 {
        (new.cube.len() / (new.seats * packs) as usize).min(MOST_PER_PACK) as i32
    } else {
        0
    };
    if draft {
        let distinct: BTreeSet<&String> = new.cube.iter().collect();
        let dealt = Dealt {
            seed: 0,
            seats: new.seats.max(0) as usize,
            packs: packs.max(0) as u32,
            pack_size: pack_size as u32,
            cube: new.cube.len(),
            bots: BTreeSet::new(),
            picks: BTreeMap::new(),
        };
        if distinct.len() != new.cube.len() || pack_size == 0 || draft::pod(&dealt).is_err() {
            return Err(Problem::invalid(
                "play.cube_unusable",
                "The cube must hold each card once and enough cards for every pack.",
            ));
        }
    }
    let table_id = Uuid::now_v7();
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let made = sqlx::query!(
        "INSERT INTO play_tables (table_id, host_id, game_id, kind, seats) VALUES ($1, $2, $3, $4, $5)",
        table_id,
        actor.user.0,
        new.game_id,
        new.kind,
        new.seats
    )
    .execute(&mut *tx)
    .await;
    checked(
        made,
        "play.table_invalid",
        "A table is a match or a draft of two to eight seats.",
    )?;
    sqlx::query!(
        "INSERT INTO players (table_id, seat, user_id) VALUES ($1, 0, $2)",
        table_id,
        actor.user.0
    )
    .execute(&mut *tx)
    .await?;
    if draft {
        let seed = i64::from_le_bytes(
            Uuid::new_v4().as_bytes()[..8]
                .try_into()
                .expect("eight bytes"),
        );
        let made = sqlx::query!(
            "INSERT INTO drafts (table_id, seed, packs, pack_size, cube, pick_seconds) \
             VALUES ($1, $2, $3, $4, $5, coalesce($6, 86400))",
            table_id,
            seed,
            packs,
            pack_size,
            &new.cube,
            new.pick_seconds
        )
        .execute(&mut *tx)
        .await;
        checked(
            made,
            "play.timer_invalid",
            "A pick may wait a second or more.",
        )?;
    }
    let table = view(&mut tx, table_id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(table)))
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
    params(("table_id" = Uuid, Path, description = "The table."), ("user_id" = Uuid, Path, description = "Who is invited.")),
    responses((status = 204)))]
pub(crate) async fn invite(
    State(area): State<Play>,
    actor: Actor,
    InPath((table_id, invitee)): InPath<(Uuid, Uuid)>,
) -> Result<StatusCode> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let table = view(&mut tx, table_id).await?;
    if table.host_id != actor.user.0 || table.state != "open" {
        return Err(Problem::forbidden());
    }
    sqlx::query!(
        "INSERT INTO invitations (table_id, invitee_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        table_id,
        invitee
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let notice = Notice {
        kind: INVITED,
        payload: json!({ "table_id": table_id, "game_id": table.game_id, "kind": table.kind }),
        summary: format!("You were invited to a {} table.", table.kind),
    };
    area.inner
        .notifications
        .notify(UserId(invitee), &notice)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Take the next free seat at an open table one was invited to.
#[utoipa::path(post, path = "/tables/{table_id}/seats", tag = "play",
    params(("table_id" = Uuid, Path, description = "The table.")), responses((status = 200, body = TableView)))]
pub(crate) async fn take_seat(
    State(area): State<Play>,
    actor: Actor,
    InPath(table_id): InPath<Uuid>,
) -> Result<Json<TableView>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let table = view(&mut tx, table_id).await?;
    let seated = table
        .players
        .iter()
        .any(|player| player.user_id == Some(actor.user.0));
    if !seated {
        let free =
            (0..table.seats).find(|seat| table.players.iter().all(|player| player.seat != *seat));
        let (Some(seat), true, true) = (
            free,
            table.invited.contains(&actor.user.0),
            table.state == "open",
        ) else {
            return Err(Problem::conflict(
                "play.no_seat",
                "There is no seat for you at this table.",
            ));
        };
        sqlx::query!(
            "INSERT INTO players (table_id, seat, user_id) VALUES ($1, $2, $3)",
            table_id,
            seat,
            actor.user.0
        )
        .execute(&mut *tx)
        .await?;
    }
    let table = view(&mut tx, table_id).await?;
    tx.commit().await?;
    Ok(Json(table))
}

/// Start a table the reader hosts: a bot takes every seat nobody has, and a draft's timer
/// starts.
#[utoipa::path(post, path = "/tables/{table_id}/start", tag = "play",
    params(("table_id" = Uuid, Path, description = "The table.")), responses((status = 200, body = TableView)))]
pub(crate) async fn start(
    State(area): State<Play>,
    actor: Actor,
    InPath(table_id): InPath<Uuid>,
) -> Result<Json<TableView>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let table = view(&mut tx, table_id).await?;
    if table.host_id != actor.user.0 {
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
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE play_tables SET state = 'playing', started_at = now() WHERE table_id = $1",
        table_id
    )
    .execute(&mut *tx)
    .await?;
    let table = view(&mut tx, table_id).await?;
    tx.commit().await?;
    Ok(Json(table))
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
        .map(|player| player.seat as usize);
    let draft = sqlx::query!(
        "SELECT seed, packs, pack_size, cube FROM drafts WHERE table_id = $1",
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
        (
            (pick.seat as usize, pick.round as u32, pick.pick as u32),
            pick.item as u32,
        )
    })
    .collect();
    let bots = table
        .players
        .iter()
        .filter(|player| player.user_id.is_none() || player.dropped)
        .map(|player| player.seat as usize)
        .collect();
    let dealt = Dealt {
        seed: draft.seed,
        seats: table.seats as usize,
        packs: draft.packs as u32,
        pack_size: draft.pack_size as u32,
        cube: draft.cube.len(),
        bots,
        picks,
    };
    Ok((dealt, draft.cube, seat))
}

pub(crate) fn shown(dealt: &Dealt, cube: &[String], seat: usize) -> Result<DraftView> {
    let standing = draft::standing(dealt, seat).map_err(Problem::internal)?;
    let named = |items: &[u32]| {
        items
            .iter()
            .map(|item| cube[*item as usize].clone())
            .collect()
    };
    let (round, pick, pack) = match &standing.waiting {
        Some((round, pick, pack)) => (Some(*round), Some(*pick), Some(named(pack))),
        None => (None, None, None),
    };
    Ok(DraftView {
        seat: seat as i32,
        pool: named(&standing.pool),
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
    params(("table_id" = Uuid, Path, description = "The table.")), request_body = Pick,
    responses((status = 200, body = DraftView)))]
pub(crate) async fn pick(
    State(area): State<Play>,
    actor: Actor,
    InPath(table_id): InPath<Uuid>,
    Body(chosen): Body<Pick>,
) -> Result<Json<DraftView>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let (mut dealt, cube, seat) = dealt(&mut tx, actor.user, table_id).await?;
    let standing = draft::standing(&dealt, seat).map_err(Problem::internal)?;
    let item = cube
        .iter()
        .position(|item| *item == chosen.item)
        .map(|item| item as u32);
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
        seat as i32,
        round as i32,
        pick as i32,
        item as i32
    )
    .execute(&mut *tx)
    .await?;
    dealt.picks.insert((seat, round, pick), item);
    let view = shown(&dealt, &cube, seat)?;
    if view.done {
        sqlx::query!("SELECT finish($1)", table_id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Json(view))
}

/// Record the reader's result at a table they sit at.
#[utoipa::path(put, path = "/tables/{table_id}/result", tag = "play",
    params(("table_id" = Uuid, Path, description = "The table.")), request_body = Reported,
    responses((status = 204)))]
pub(crate) async fn report(
    State(area): State<Play>,
    actor: Actor,
    InPath(table_id): InPath<Uuid>,
    Body(reported): Body<Reported>,
) -> Result<StatusCode> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let table = view(&mut tx, table_id).await?;
    if !table
        .players
        .iter()
        .any(|player| player.user_id == Some(actor.user.0))
    {
        return Err(Problem::not_found());
    }
    let written = sqlx::query!(
        "INSERT INTO results (table_id, user_id, result, games_won, games_lost) VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (table_id, user_id) DO UPDATE SET result = EXCLUDED.result, games_won = EXCLUDED.games_won, \
         games_lost = EXCLUDED.games_lost, reported_at = now()",
        table_id,
        actor.user.0,
        reported.result,
        reported.games_won,
        reported.games_lost
    )
    .execute(&mut *tx)
    .await;
    checked(
        written,
        "play.result_invalid",
        "A result is a win, a loss, or a draw.",
    )?;
    if let Some(feed) = &area.inner.feed {
        let shared = json!({
            "game_id": table.game_id,
            "kind": table.kind,
            "seats": table.seats,
            "result": reported.result,
            "games_won": reported.games_won,
            "games_lost": reported.games_lost,
        });
        feed.share(&mut tx, &MATCH_RESULT, actor.user, &shared)
            .await?;
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
