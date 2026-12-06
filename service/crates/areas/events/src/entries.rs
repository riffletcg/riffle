//! Registering for an event, and the list each player submits: kept as it stood when it was
//! submitted, and locked when the event starts. A player submits a list the service can read,
//! or shares one saved version of a list with the event by sending its text, which the
//! event's organiser alone then reads.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use riffle_service_kernel::request::{Body, InPath};
use riffle_service_kernel::{Actor, Problem, Result, SpaceId};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{Events, event, organised};

/// A list to submit.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum Submission {
    /// One saved version of a list, shared with the event as its text in the core's list
    /// format. Only the event's organiser reads it, and only the copy kept with the
    /// registration: the list itself stays as private as it was.
    Shared {
        list_id: String,
        version_id: String,
        text: String,
    },
    /// A list the service can read, the player's own or one shared with them, whose latest
    /// version is kept.
    Readable { space_id: SpaceId, list_id: String },
}

/// A registration, with the list submitted, as the organiser checks it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Registration {
    pub user_id: Uuid,
    #[serde(with = "time::serde::rfc3339")]
    pub registered_at: OffsetDateTime,
    pub list_id: Option<String>,
    pub list_version: Option<String>,
    /// The list's text in the core's list format, as it stood when it was submitted.
    pub list_text: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub submitted_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub locked_at: Option<OffsetDateTime>,
}

fn closed() -> Problem {
    Problem::conflict(
        "events.registration_closed",
        "Registration has closed for this event.",
    )
}

/// Register the reader for an open event of a group they are in.
#[utoipa::path(put, path = "/events/{event_id}/registration", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), responses((status = 204)))]
pub(crate) async fn register(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
) -> Result<StatusCode> {
    let mut tx = area.reading(&actor).await?;
    if event(&mut tx, event_id).await?.state != "open" {
        return Err(closed());
    }
    sqlx::query!(
        "INSERT INTO registrations (event_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        event_id,
        actor.user.0
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Withdraw the reader's registration while the event is open.
#[utoipa::path(delete, path = "/events/{event_id}/registration", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), responses((status = 204)))]
pub(crate) async fn withdraw(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
) -> Result<StatusCode> {
    let mut tx = area.reading(&actor).await?;
    if event(&mut tx, event_id).await?.state != "open" {
        return Err(closed());
    }
    sqlx::query!(
        "DELETE FROM registrations WHERE event_id = $1 AND user_id = $2",
        event_id,
        actor.user.0
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Submit the list the reader will play, as it stands now. It can be submitted again until
/// the event starts.
#[utoipa::path(put, path = "/events/{event_id}/registration/list", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), request_body = Submission,
    responses((status = 204)))]
pub(crate) async fn submit(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
    Body(submission): Body<Submission>,
) -> Result<StatusCode> {
    let mut tx = area.reading(&actor).await?;
    let game = event(&mut tx, event_id).await?.game_id;
    let (space, list_id, version_id, text) = match submission {
        Submission::Shared {
            list_id,
            version_id,
            text,
        } => {
            let named = !list_id.trim().is_empty() && !version_id.trim().is_empty();
            if !named || riffle_core_lists::parse(&game, &text).entries.is_empty() {
                return Err(Problem::invalid(
                    "events.list_malformed",
                    "A shared list names its list and version, and its text reads as a list of the event's game.",
                ));
            }
            (actor.space, list_id, version_id, text)
        }
        Submission::Readable { space_id, list_id } => {
            let version = area
                .inner
                .lists
                .submitted(&actor, space_id, &list_id)
                .await?
                .ok_or_else(|| {
                    Problem::invalid(
                        "events.list_unreadable",
                        "The list is not one you can read, or it has no version.",
                    )
                })?;
            (space_id, list_id, version.version_id, version.text)
        }
    };
    let submitted = sqlx::query!(
        "UPDATE registrations SET list_space = $3, list_id = $4, list_version = $5, list_text = $6, \
         submitted_at = now() WHERE event_id = $1 AND user_id = $2 AND locked_at IS NULL",
        event_id,
        actor.user.0,
        space.0,
        list_id,
        version_id,
        text
    )
    .execute(&mut *tx)
    .await?;
    if submitted.rows_affected() == 0 {
        return Err(closed());
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Everyone registered for an event the reader organises, with the lists they submitted, for
/// a judge to check.
#[utoipa::path(get, path = "/events/{event_id}/registrations", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), responses((status = 200, body = [Registration])))]
pub(crate) async fn list_registrations(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
) -> Result<Json<Vec<Registration>>> {
    let mut tx = area.reading(&actor).await?;
    organised(&mut tx, &actor, event_id).await?;
    let registrations = sqlx::query_as!(
        Registration,
        "SELECT user_id, registered_at, list_id, list_version, list_text, submitted_at, locked_at \
         FROM registrations WHERE event_id = $1 ORDER BY registered_at",
        event_id
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(registrations))
}
