//! An event's rounds: pairing each by the Swiss system, the result recorded at each table,
//! the standings that follow, and the judges called to a table.

use std::collections::BTreeSet;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use riffle_core_api::PlayedTable;
use riffle_core_pairings as pairings;
use riffle_service_kernel::request::{Body, InPath};
use riffle_service_kernel::{Actor, Problem, Result as Answer, UserId};
use riffle_service_notifications::Notice;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{Events, JUDGE_CALLED, event, organised};

/// One table of a round: two players, or one with a bye, and its result once recorded. A
/// player who was erased is no one.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = RoundTable)]
pub struct TableView {
    pub round: i32,
    pub table_no: i32,
    pub first_id: Option<Uuid>,
    /// Empty for a bye.
    pub second_id: Option<Uuid>,
    pub first_wins: Option<i32>,
    pub second_wins: Option<i32>,
    pub draws: Option<i32>,
}

/// The games each player at a table won, and the games drawn.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Result {
    pub first_wins: i32,
    pub second_wins: i32,
    #[serde(default)]
    pub draws: i32,
}

/// A player's place: points, three for a match won or a bye and one for a match drawn.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Standing {
    pub user_id: Uuid,
    pub points: i32,
    pub wins: i32,
    pub losses: i32,
    pub draws: i32,
}

/// A judge to call to a table.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Call {
    pub round: i32,
    pub table_no: i32,
}

/// A judge call, and how it was resolved.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CallView {
    pub call_id: Uuid,
    pub caller_id: Uuid,
    pub round: i32,
    pub table_no: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub called_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub resolved_at: Option<OffsetDateTime>,
    pub resolution: Option<String>,
}

/// How the organiser resolved a call.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Resolution {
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
        })
        .collect();
    (players.iter().map(Uuid::to_string).collect(), tables)
}

/// A player the core named, who is always one of those it was given.
fn player(id: &str) -> Uuid {
    Uuid::parse_str(id).expect("the core names only the players it was given")
}

/// The standings that follow from an event's tables, best first, for the players given.
fn standings(players: &[Uuid], tables: &[TableView]) -> Vec<Standing> {
    let (players, tables) = for_the_core(players, tables);
    let number = |count: u32| i32::try_from(count).unwrap_or(i32::MAX);
    pairings::standings(&players, &tables)
        .standings
        .into_iter()
        .map(|standing| Standing {
            user_id: player(&standing.player),
            points: number(standing.points),
            wins: number(standing.wins),
            losses: number(standing.losses),
            draws: number(standing.draws),
        })
        .collect()
}

/// Pair the next round of a running event the reader organises, once every table of the
/// round before has its result.
#[utoipa::path(post, path = "/events/{event_id}/rounds", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), responses((status = 201, body = [TableView])))]
pub(crate) async fn pair_round(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
) -> Answer<(StatusCode, Json<Vec<TableView>>)> {
    let mut tx = area.reading(&actor).await?;
    if organised(&mut tx, &actor, event_id).await?.state != "running" {
        return Err(Problem::conflict(
            "events.not_running",
            "Rounds are paired while an event runs.",
        ));
    }
    let played = tables(&mut tx, event_id).await?;
    if played
        .iter()
        .any(|table| table.second_id.is_some() && table.first_wins.is_none())
    {
        return Err(Problem::conflict(
            "events.round_unfinished",
            "Every table of the round has to record its result first.",
        ));
    }
    let players = sqlx::query_scalar!(
        "SELECT user_id FROM registrations WHERE event_id = $1 ORDER BY registered_at",
        event_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let (ids, read) = for_the_core(&players, &played);
    let round = played.last().map_or(1, |table| table.round + 1);
    for (place, table) in pairings::pair_round(&ids, &read).tables.iter().enumerate() {
        sqlx::query!(
            "INSERT INTO pairings (event_id, round, table_no, first_id, second_id) VALUES ($1, $2, $3, $4, $5)",
            event_id,
            round,
            place as i32 + 1,
            player(&table.first),
            table.second.as_deref().map(player)
        )
        .execute(&mut *tx)
        .await?;
    }
    let paired = tables(&mut tx, event_id).await?;
    tx.commit().await?;
    let paired = paired
        .into_iter()
        .filter(|table| table.round == round)
        .collect();
    Ok((StatusCode::CREATED, Json(paired)))
}

/// A round's tables, for the organiser and the players.
#[utoipa::path(get, path = "/events/{event_id}/rounds/{round}", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), ("round" = i32, Path, description = "The round.")),
    responses((status = 200, body = [TableView])))]
pub(crate) async fn read_round(
    State(area): State<Events>,
    actor: Actor,
    InPath((event_id, round)): InPath<(Uuid, i32)>,
) -> Answer<Json<Vec<TableView>>> {
    let mut tx = area.reading(&actor).await?;
    let tables: Vec<TableView> = tables(&mut tx, event_id)
        .await?
        .into_iter()
        .filter(|table| table.round == round)
        .collect();
    if tables.is_empty() {
        return Err(Problem::not_found());
    }
    Ok(Json(tables))
}

/// Record the result at a table: someone who plays at it, or the organiser, may.
#[utoipa::path(put, path = "/events/{event_id}/rounds/{round}/tables/{table_no}/result", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), ("round" = i32, Path, description = "The round."),
        ("table_no" = i32, Path, description = "The table.")),
    request_body = Result, responses((status = 204)))]
pub(crate) async fn report(
    State(area): State<Events>,
    actor: Actor,
    InPath((event_id, round, table_no)): InPath<(Uuid, i32, i32)>,
    Body(result): Body<Result>,
) -> Answer<StatusCode> {
    if result.first_wins < 0 || result.second_wins < 0 || result.draws < 0 {
        return Err(Problem::invalid(
            "events.result_invalid",
            "A result counts games, none of them below zero.",
        ));
    }
    let mut tx = area.reading(&actor).await?;
    if event(&mut tx, event_id).await?.state != "running" {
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
        actor.user.0
    )
    .execute(&mut *tx)
    .await?;
    if recorded.rows_affected() == 0 {
        return Err(Problem::not_found());
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The standings of an event, best first, for the organiser and the players.
#[utoipa::path(get, path = "/events/{event_id}/standings", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), responses((status = 200, body = [Standing])))]
pub(crate) async fn standings_of(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
) -> Answer<Json<Vec<Standing>>> {
    let mut tx = area.reading(&actor).await?;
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
    Ok(Json(standings(&players, &played)))
}

/// The judge calls at an event the reader organises, oldest first, resolved or not.
#[utoipa::path(get, path = "/events/{event_id}/judge-calls", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), responses((status = 200, body = [CallView])))]
pub(crate) async fn list_calls(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
) -> Answer<Json<Vec<CallView>>> {
    let mut tx = area.reading(&actor).await?;
    organised(&mut tx, &actor, event_id).await?;
    let calls = sqlx::query_as!(
        CallView,
        "SELECT call_id, caller_id, round, table_no, called_at, resolved_at, resolution FROM judge_calls \
         WHERE event_id = $1 ORDER BY called_at, call_id",
        event_id
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(calls))
}

/// Call a judge to a table of an event the reader plays in. The organiser is told.
#[utoipa::path(post, path = "/events/{event_id}/judge-calls", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), request_body = Call,
    responses((status = 201, body = CallView)))]
pub(crate) async fn call_judge(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
    Body(call): Body<Call>,
) -> Answer<(StatusCode, Json<CallView>)> {
    let mut tx = area.reading(&actor).await?;
    let found = event(&mut tx, event_id).await?;
    let seated = tables(&mut tx, event_id).await?.iter().any(|table| {
        (table.round, table.table_no) == (call.round, call.table_no)
            && [table.first_id, table.second_id].contains(&Some(actor.user.0))
    });
    if found.state != "running" || !seated {
        return Err(Problem::not_found());
    }
    let called = sqlx::query_as!(
        CallView,
        "INSERT INTO judge_calls (call_id, event_id, caller_id, round, table_no) VALUES ($1, $2, $3, $4, $5) \
         RETURNING call_id, caller_id, round, table_no, called_at, resolved_at, resolution",
        Uuid::now_v7(),
        event_id,
        actor.user.0,
        call.round,
        call.table_no
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    let notice = Notice {
        kind: JUDGE_CALLED,
        payload: json!({ "event_id": event_id, "round": call.round, "table_no": call.table_no }),
        summary: format!("A judge was called to table {}.", call.table_no),
    };
    area.inner
        .notifications
        .notify(UserId(found.organiser_id), &notice)
        .await?;
    Ok((StatusCode::CREATED, Json(called)))
}

/// Resolve a judge call at an event the reader organises.
#[utoipa::path(put, path = "/events/{event_id}/judge-calls/{call_id}", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), ("call_id" = Uuid, Path, description = "The call.")),
    request_body = Resolution, responses((status = 200, body = CallView)))]
pub(crate) async fn resolve_call(
    State(area): State<Events>,
    actor: Actor,
    InPath((event_id, call_id)): InPath<(Uuid, Uuid)>,
    Body(resolution): Body<Resolution>,
) -> Answer<Json<CallView>> {
    let mut tx = area.reading(&actor).await?;
    organised(&mut tx, &actor, event_id).await?;
    let resolved = sqlx::query_as!(
        CallView,
        "UPDATE judge_calls SET resolved_at = now(), resolution = $3 WHERE event_id = $1 AND call_id = $2 \
         RETURNING call_id, caller_id, round, table_no, called_at, resolved_at, resolution",
        event_id,
        call_id,
        resolution.resolution.trim()
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::not_found)?;
    tx.commit().await?;
    Ok(Json(resolved))
}
