//! An event's rounds: pairing each by the Swiss system, the result recorded at each table,
//! the standings that follow, and the judges called to a table.

use std::collections::{BTreeMap, BTreeSet};

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_core_api::{PlayedTable, Problem as CoreProblem, Scoring};
use riffle_core_pairings as pairings;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Body, InPath, InQuery, bounded};
use riffle_service_kernel::{Actor, Problem, Result as Answer, UserId};
use riffle_service_notifications::{Notice, kinds};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::judges::judging;
use crate::live::{self, Change};
use crate::{Events, RULING, event, organised};

/// The most letters a ruling on a judge call has.
const RESOLUTION_MOST: usize = 2000;

/// One table of a round: two players, or one with a bye, and its result once recorded. A
/// player who erased their account keeps their seat as a deleted player.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = RoundTable)]
pub struct TableView {
    /// The round, from one.
    pub round: i32,
    /// The table, from one.
    pub table_no: i32,
    /// The first player.
    pub first_id: Option<Uuid>,
    /// The second player; empty for a bye.
    pub second_id: Option<Uuid>,
    /// The games the first player won, once recorded.
    pub first_wins: Option<i32>,
    /// The games the second player won, once recorded.
    pub second_wins: Option<i32>,
    /// The games drawn, once recorded.
    pub draws: Option<i32>,
}

/// The games each player at a table won, and the games drawn.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Result {
    /// The games the first player won.
    #[schema(minimum = 0)]
    pub first_wins: i32,
    /// The games the second player won.
    #[schema(minimum = 0)]
    pub second_wins: i32,
    /// The games drawn; none unless given.
    #[serde(default)]
    #[schema(minimum = 0)]
    pub draws: i32,
}

/// A round's tables, and what kept it from being paired by the event's game's rules.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = EventRound)]
pub struct RoundView {
    /// The round's tables, in order.
    pub tables: Vec<TableView>,
    /// What is wrong with how the event's game is scored, in the core's problem format, such
    /// as a game whose tournament rules Riffle does not know; empty when nothing is.
    #[schema(value_type = Vec<Object>)]
    pub problems: Vec<CoreProblem>,
}

/// An event's standings, and what kept them from being worked out.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct StandingsView {
    /// Each player's place, best first; empty when there is a problem.
    pub standings: Vec<Standing>,
    /// What is wrong with how the event's game is scored, in the core's problem format;
    /// empty when nothing is.
    #[schema(value_type = Vec<Object>)]
    pub problems: Vec<CoreProblem>,
}

/// A player's place, by the points and tiebreakers of the event's game's tournament rules.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Standing {
    /// The player: a member's account, or an id of the event's own for a player the
    /// organiser entered or a deleted player.
    pub user_id: Uuid,
    /// The name the organiser entered a player with no account under, once moderation shows
    /// it.
    pub player_name: Option<String>,
    /// Whether this is a deleted player, who erased their account after the event started.
    pub deleted: bool,
    /// Their place, from 1; players level on points and every tiebreaker share one.
    pub place: i32,
    /// Their points.
    pub points: i32,
    /// Matches won, byes included.
    pub wins: i32,
    /// Matches lost.
    pub losses: i32,
    /// Matches drawn.
    pub draws: i32,
    /// The value of each of the game's tiebreakers for them, in the order the rules read
    /// them, to nine decimal places.
    pub tiebreakers: Vec<f64>,
}

/// A judge to call to a table.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Call {
    /// The round being played.
    pub round: i32,
    /// The caller's table.
    pub table_no: i32,
}

/// A judge call, and how it was resolved.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CallView {
    /// The call's id.
    pub call_id: Uuid,
    /// The player who called.
    pub caller_id: Uuid,
    /// The round it was called in.
    pub round: i32,
    /// The table it was called to.
    pub table_no: i32,
    /// When it was called.
    #[serde(with = "time::serde::rfc3339")]
    pub called_at: OffsetDateTime,
    /// When it was resolved, if it has been.
    #[serde(with = "time::serde::rfc3339::option")]
    pub resolved_at: Option<OffsetDateTime>,
    /// Who resolved it: the organiser or one of the event's judges.
    pub resolved_by: Option<Uuid>,
    /// The ruling, once it has passed moderation; its judge reads it at once.
    pub resolution: Option<String>,
    /// `shown`, or `held` while the ruling waits for moderation or `hidden` by a decision,
    /// which only the judge who wrote it sees.
    pub resolution_moderation: Option<String>,
}

/// How a judge or the organiser resolved a call.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Resolution {
    /// The ruling, up to two thousand letters.
    #[schema(min_length = 1, max_length = 2000)]
    pub resolution: String,
}

/// Every table the transaction may read of an event, by round.
async fn tables(tx: &mut PgConnection, event_id: Uuid) -> Answer<Vec<TableView>> {
    Ok(sqlx::query_as!(
        TableView,
        "SELECT round, table_no, first_id, second_id, first_wins, second_wins, draws FROM pairings \
         WHERE event_id = $1 ORDER BY round, table_no",
        event_id
    )
    .fetch_all(tx)
    .await?)
}

/// How an event's game scores it, as the core gives its tournament rules, or what keeps it
/// from being scored.
fn scoring(game: &str) -> std::result::Result<Scoring, Vec<CoreProblem>> {
    let scored = pairings::scoring(game);
    scored.scoring.ok_or(scored.problems)
}

/// The refusal to pair a round of a game whose rules the core does not know.
fn unscored(problems: &[CoreProblem]) -> Problem {
    Problem::conflict(
        "events.game_unscored",
        "Riffle does not know this game's tournament rules, so it cannot pair its rounds.",
    )
    .with_errors(problems)
}

/// The seed of an event's random tiebreaker, from its id, so that every reader sees one order.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the seed keeps the low 32 bits of the folded id"
)]
fn seed(event_id: Uuid) -> u32 {
    let id = event_id.as_u128();
    (id ^ (id >> 32) ^ (id >> 64) ^ (id >> 96)) as u32
}

/// The players and tables of an event as the core reads them.
fn for_the_core(players: &[Uuid], tables: &[TableView]) -> (Vec<String>, Vec<PlayedTable>) {
    let id = |player: Option<Uuid>| player.map(|player| player.to_string());
    let count = |wins: Option<i32>| wins.and_then(|wins| u32::try_from(wins).ok());
    let tables = tables
        .iter()
        .map(|table| PlayedTable {
            first: id(table.first_id),
            second: id(table.second_id),
            first_wins: count(table.first_wins),
            second_wins: count(table.second_wins),
            drawn_games: count(table.draws).unwrap_or(0),
        })
        .collect();
    (players.iter().map(Uuid::to_string).collect(), tables)
}

/// A player the core named, who is always one of those it was given.
fn player(id: &str) -> Uuid {
    Uuid::parse_str(id).expect("the core names only the players it was given")
}

/// The standings that follow from an event's tables, best first, for the players given, by
/// its game's rules, naming the players who are not members by their own account.
fn standings(
    found: &crate::EventView,
    players: &[Uuid],
    tables: &[TableView],
    named: &BTreeMap<Uuid, (Option<String>, bool)>,
) -> StandingsView {
    let scoring = match scoring(&found.game_id) {
        Ok(scoring) => scoring,
        Err(problems) => {
            return StandingsView {
                standings: Vec::new(),
                problems,
            };
        }
    };
    let (players, tables) = for_the_core(players, tables);
    let number = |count: u32| i32::try_from(count).unwrap_or(i32::MAX);
    let ranked = pairings::standings(&players, &tables, &scoring, seed(found.event_id));
    let standings = ranked
        .standings
        .into_iter()
        .map(|standing| {
            let user_id = player(&standing.player);
            let (player_name, deleted) = named.get(&user_id).cloned().unwrap_or_default();
            Standing {
                user_id,
                player_name,
                deleted,
                place: number(standing.place),
                points: number(standing.points),
                wins: number(standing.wins),
                losses: number(standing.losses),
                draws: number(standing.draws),
                tiebreakers: standing.tiebreakers,
            }
        })
        .collect();
    StandingsView {
        standings,
        problems: ranked.problems,
    }
}

/// Pair the next round of a running event the reader organises by its game's tournament
/// rules, once every table of the round before has its result, and while the Swiss rounds
/// planned, if any, are not all paired. A game whose rules Riffle does not know is refused
/// with `events.game_unscored`, carrying the core's problems.
#[utoipa::path(post, path = "/{event_id}/rounds", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), Key), responses((status = 201, body = RoundView)))]
pub(crate) async fn pair_round(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath(event_id): InPath<Uuid>,
) -> Answer<Response> {
    let mut tx = area.reading(&actor).await?;
    let found = organised(&mut tx, &actor, event_id).await?;
    let paired = once(&mut tx, &actor, &key, (), StatusCode::CREATED, move |tx, ()| {
        Box::pin(async move {
            if found.state != "running" {
                return Err(Problem::conflict(
                    "events.not_running",
                    "Rounds are paired while an event runs.",
                ));
            }
            let played = tables(tx, event_id).await?;
            if played
                .iter()
                .any(|table| table.second_id.is_some() && table.first_wins.is_none())
            {
                return Err(Problem::conflict(
                    "events.round_unfinished",
                    "Every table of the round has to record its result first.",
                ));
            }
            // A deleted player has left the event: they keep their place and are paired no more.
            let players = sqlx::query_scalar!(
                "SELECT user_id FROM registrations WHERE event_id = $1 AND NOT deleted ORDER BY registered_at",
                event_id
            )
            .fetch_all(&mut **tx)
            .await?;
            let round = played.last().map_or(1, |table| table.round + 1);
            if found.swiss_rounds.is_some_and(|planned| round > planned) {
                return Err(Problem::conflict(
                    "events.rounds_planned_paired",
                    "Every Swiss round planned is paired; plan more to pair another.",
                ));
            }
            let scoring = scoring(&found.game_id).map_err(|problems| unscored(&problems))?;
            let (ids, read) = for_the_core(&players, &played);
            let paired = pairings::pair_round(&ids, &read, &scoring, seed(event_id));
            if !paired.problems.is_empty() {
                return Err(unscored(&paired.problems));
            }
            for (table_no, table) in (1..).zip(&paired.tables) {
                sqlx::query!(
                    "INSERT INTO pairings (event_id, round, table_no, first_id, second_id) VALUES ($1, $2, $3, $4, $5)",
                    event_id,
                    round,
                    table_no,
                    player(&table.first),
                    table.second.as_deref().map(player)
                )
                .execute(&mut **tx)
                .await?;
            }
            live::record(tx, event_id, Change::Pairing { round }).await?;
            round_of(tx, &found, round).await
        })
    })
    .await?;
    tx.commit().await?;
    Ok(paired)
}

/// A round of an event as the transaction may read it, with what is wrong with how its game
/// is scored; not found when the round has no tables.
async fn round_of(
    tx: &mut PgConnection,
    found: &crate::EventView,
    round: i32,
) -> Answer<RoundView> {
    let tables: Vec<TableView> = tables(tx, found.event_id)
        .await?
        .into_iter()
        .filter(|table| table.round == round)
        .collect();
    if tables.is_empty() {
        return Err(Problem::not_found());
    }
    Ok(RoundView {
        tables,
        problems: scoring(&found.game_id).err().unwrap_or_default(),
    })
}

/// A round's tables, for the organiser, the judges, and the players.
#[utoipa::path(get, path = "/{event_id}/rounds/{round}", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), ("round" = i32, Path, description = "The round.")),
    responses((status = 200, body = RoundView)))]
pub(crate) async fn read_round(
    State(area): State<Events>,
    actor: Actor,
    InPath((event_id, round)): InPath<(Uuid, i32)>,
) -> Answer<Json<RoundView>> {
    let mut tx = area.reading(&actor).await?;
    let found = event(&mut tx, event_id).await?;
    Ok(Json(round_of(&mut tx, &found, round).await?))
}

/// Record the result at a table: someone who plays at it, or the organiser, may.
#[utoipa::path(put, path = "/{event_id}/rounds/{round}/tables/{table_no}/result", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), ("round" = i32, Path, description = "The round."),
        ("table_no" = i32, Path, description = "The table."), Key),
    request_body = Result, responses((status = 204)))]
pub(crate) async fn report(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath((event_id, round, table_no)): InPath<(Uuid, i32, i32)>,
    Body(result): Body<Result>,
) -> Answer<Response> {
    if result.first_wins < 0 || result.second_wins < 0 || result.draws < 0 {
        return Err(Problem::invalid(
            "events.result_invalid",
            "A result counts games, none of them below zero.",
        ));
    }
    let reporter = actor.user;
    let mut tx = area.reading(&actor).await?;
    let recorded = once(
        &mut tx,
        &actor,
        &key,
        result,
        StatusCode::NO_CONTENT,
        move |tx, result| {
            Box::pin(async move {
                if event(tx, event_id).await?.state != "running" {
                    return Err(Problem::conflict(
                        "events.not_running",
                        "Results are recorded while an event runs.",
                    ));
                }
                let recorded = sqlx::query!(
                    "UPDATE pairings SET first_wins = $4, second_wins = $5, draws = $6, reported_by = $7 \
                     WHERE event_id = $1 AND round = $2 AND table_no = $3 AND second_id IS NOT NULL",
                    event_id,
                    round,
                    table_no,
                    result.first_wins,
                    result.second_wins,
                    result.draws,
                    reporter.0
                )
                .execute(&mut **tx)
                .await?;
                if recorded.rows_affected() == 0 {
                    return Err(Problem::not_found());
                }
                let change = Change::Result {
                    round,
                    table_no,
                };
                live::record(tx, event_id, change).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(recorded)
}

/// The standings of an event, best first, by its game's tournament rules, for the organiser,
/// the judges, and the players, with the names of the players the organiser entered and the
/// deleted players marked.
#[utoipa::path(get, path = "/{event_id}/standings", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), responses((status = 200, body = StandingsView)))]
pub(crate) async fn standings_of(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
) -> Answer<Json<StandingsView>> {
    let mut tx = area.reading(&actor).await?;
    let found = event(&mut tx, event_id).await?;
    let played = tables(&mut tx, event_id).await?;
    if played.is_empty() {
        return Err(Problem::not_found());
    }
    let players: BTreeSet<Uuid> = played
        .iter()
        .flat_map(|table| [table.first_id, table.second_id])
        .flatten()
        .collect();
    let players: Vec<Uuid> = players.into_iter().collect();
    let named = sqlx::query!(
        r#"SELECT user_id AS "user_id!", player_name, deleted AS "deleted!" FROM named_players($1)"#,
        event_id
    )
    .fetch_all(&mut *tx)
    .await?
    .into_iter()
    .map(|row| (row.user_id, (row.player_name, row.deleted)))
    .collect();
    Ok(Json(standings(&found, &players, &played, &named)))
}

/// Which calls of an event to read.
enum Calls {
    One(Uuid),
    After(Option<Uuid>, i64),
}

/// An event's calls as the reader may see them, oldest first: the ruling of a call is read
/// once it has passed moderation, and by the judge who wrote it at once.
async fn calls(tx: &mut PgConnection, event_id: Uuid, which: Calls) -> Answer<Vec<CallView>> {
    let (one, after, most) = match which {
        Calls::One(call) => (Some(call), None, 1),
        Calls::After(after, most) => (None, after, most),
    };
    Ok(sqlx::query_as!(
        CallView,
        "SELECT call_id, caller_id, round, table_no, called_at, resolved_at, resolved_by, \
             CASE WHEN resolution_moderation = 'shown' OR resolved_by = kernel.acting_user() \
                 THEN resolution END AS resolution, \
             resolution_moderation \
         FROM judge_calls WHERE event_id = $1 AND ($2::uuid IS NULL OR call_id = $2) \
             AND ($3::uuid IS NULL OR call_id > $3) \
         ORDER BY call_id LIMIT $4",
        event_id,
        one,
        after,
        most
    )
    .fetch_all(tx)
    .await?)
}

/// One call of an event, as the reader may see it.
async fn call(tx: &mut PgConnection, event_id: Uuid, call_id: Uuid) -> Answer<CallView> {
    calls(tx, event_id, Calls::One(call_id))
        .await?
        .pop()
        .ok_or_else(Problem::not_found)
}

/// The judge calls at an event the reader organises or judges, oldest first, resolved or not.
#[utoipa::path(get, path = "/{event_id}/judge-calls", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), PageRequest),
    responses((status = 200, body = Page<CallView>)))]
pub(crate) async fn list_calls(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
    InQuery(page): InQuery<PageRequest>,
) -> Answer<Json<Page<CallView>>> {
    let mut tx = area.reading(&actor).await?;
    judging(&mut tx, &actor, event_id).await?;
    let listed = calls(
        &mut tx,
        event_id,
        Calls::After(page.after::<Uuid>()?, page.size() + 1),
    )
    .await?;
    Ok(Json(Page::new(listed, page.size(), |call| call.call_id)))
}

/// Call a judge to a table of an event the reader plays in. The organiser and the event's
/// judges are told.
#[utoipa::path(post, path = "/{event_id}/judge-calls", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), Key), request_body = Call,
    responses((status = 201, body = CallView)))]
pub(crate) async fn call_judge(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath(event_id): InPath<Uuid>,
    Body(call): Body<Call>,
) -> Answer<Response> {
    let caller = actor.user;
    let mut tx = area.reading(&actor).await?;
    let called = once(&mut tx, &actor, &key, call, StatusCode::CREATED, move |tx, call| {
        Box::pin(async move {
            let found = event(tx, event_id).await?;
            let seated = tables(tx, event_id).await?.iter().any(|table| {
                (table.round, table.table_no) == (call.round, call.table_no)
                    && [table.first_id, table.second_id].contains(&Some(caller.0))
            });
            if found.state != "running" || !seated {
                return Err(Problem::not_found());
            }
            let call_id = Uuid::now_v7();
            sqlx::query!(
                "INSERT INTO judge_calls (call_id, event_id, caller_id, round, table_no) VALUES ($1, $2, $3, $4, $5)",
                call_id,
                event_id,
                caller.0,
                call.round,
                call.table_no
            )
            .execute(&mut **tx)
            .await?;
            let judges = sqlx::query_scalar!(r#"SELECT judges_told($1) AS "judge!""#, event_id)
                .fetch_all(&mut **tx)
                .await?;
            let notice = Notice {
                kind: &kinds::JUDGE_CALLED,
                payload: json!({ "event_id": event_id, "round": call.round, "table_no": call.table_no }),
            };
            for told in [found.organiser_id].into_iter().chain(judges) {
                riffle_service_notifications::notice(tx, UserId(told), &notice).await?;
            }
            let change = Change::JudgeCall {
                round: call.round,
                table_no: call.table_no,
            };
            live::record(tx, event_id, change).await?;
            // The caller reads their own call.
            self::call(tx, event_id, call_id).await
        })
    })
    .await?;
    tx.commit().await?;
    Ok(called)
}

/// Resolve a judge call at an event the reader organises or judges. The ruling passes
/// moderation before anyone else reads it.
#[utoipa::path(put, path = "/{event_id}/judge-calls/{call_id}", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), ("call_id" = Uuid, Path, description = "The call."), Key),
    request_body = Resolution, responses((status = 200, body = CallView)))]
pub(crate) async fn resolve_call(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath((event_id, call_id)): InPath<(Uuid, Uuid)>,
    Body(resolution): Body<Resolution>,
) -> Answer<Response> {
    let ruling = bounded("resolution", &resolution.resolution, RESOLUTION_MOST)?.to_owned();
    let (judge, moderation) = (actor.user, area.inner.moderation.clone());
    let mut tx = area.reading(&actor).await?;
    judging(&mut tx, &actor, event_id).await?;
    let resolved = once(
        &mut tx,
        &actor,
        &key,
        resolution,
        StatusCode::OK,
        move |tx, _resolution| {
            Box::pin(async move {
                let state = moderation
                    .gate(tx, judge, RULING, call_id, &ruling)
                    .await?
                    .as_str();
                let resolved = sqlx::query!(
                    "UPDATE judge_calls SET resolved_at = now(), resolved_by = $3, resolution = $4, \
                         resolution_moderation = $5 \
                     WHERE event_id = $1 AND call_id = $2",
                    event_id,
                    call_id,
                    judge.0,
                    ruling,
                    state
                )
                .execute(&mut **tx)
                .await?;
                if resolved.rows_affected() == 0 {
                    return Err(Problem::not_found());
                }
                let resolved = call(tx, event_id, call_id).await?;
                let change = Change::JudgeCall {
                    round: resolved.round,
                    table_no: resolved.table_no,
                };
                live::record(tx, event_id, change).await?;
                Ok(resolved)
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(resolved)
}
