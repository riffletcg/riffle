//! An event's judges. The organiser appoints them from the event's group, one event at a
//! time. A judge reads the registrations, submitted lists, tables, results, and standings of
//! the events they judge, and reads and resolves their judge calls, and of no other event;
//! they write nothing but rulings.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::InPath;
use riffle_service_kernel::{Actor, Problem, Result, UserId};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{EventView, Events, event, organised};

/// A judge of an event.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Judge {
    /// The judge.
    pub user_id: Uuid,
    /// When the organiser appointed them.
    #[serde(with = "time::serde::rfc3339")]
    pub appointed_at: OffsetDateTime,
}

/// Go on only for the event's organiser or one of its judges: anyone else at the event is
/// refused, and anyone outside it finds nothing.
pub(crate) async fn judging(
    tx: &mut PgConnection,
    actor: &Actor,
    event_id: Uuid,
) -> Result<EventView> {
    let found = event(tx, event_id).await?;
    let judges = sqlx::query_scalar!(r#"SELECT judge_of($1) AS "judges!""#, event_id)
        .fetch_one(tx)
        .await?;
    if found.organiser_id == actor.user.0 || judges {
        Ok(found)
    } else {
        Err(Problem::forbidden())
    }
}

/// The judges of an event, for its organiser and its judges.
#[utoipa::path(get, path = "/{event_id}/judges", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), responses((status = 200, body = [Judge])))]
pub(crate) async fn list_judges(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
) -> Result<Json<Vec<Judge>>> {
    let mut tx = area.reading(&actor).await?;
    judging(&mut tx, &actor, event_id).await?;
    let judges = sqlx::query_as!(
        Judge,
        "SELECT user_id, appointed_at FROM judges WHERE event_id = $1 ORDER BY appointed_at, user_id",
        event_id
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(judges))
}

/// Appoint a member of the event's group to judge an event the reader organises.
#[utoipa::path(put, path = "/{event_id}/judges/{user_id}", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."),
        ("user_id" = UserId, Path, description = "The member to appoint."), Key),
    responses((status = 204)))]
pub(crate) async fn appoint(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath((event_id, judge)): InPath<(Uuid, UserId)>,
) -> Result<Response> {
    let mut tx = area.reading(&actor).await?;
    let found = organised(&mut tx, &actor, event_id).await?;
    if !area
        .inner
        .social
        .groups_of(judge)
        .await?
        .contains(&found.group_id)
    {
        return Err(Problem::not_found());
    }
    let appointed = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                sqlx::query!(
                    "INSERT INTO judges (event_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
                    event_id,
                    judge.0
                )
                .execute(&mut **tx)
                .await?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(appointed)
}

/// Stop someone judging an event the reader organises.
#[utoipa::path(delete, path = "/{event_id}/judges/{user_id}", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."),
        ("user_id" = UserId, Path, description = "The judge."), Key),
    responses((status = 204)))]
pub(crate) async fn dismiss(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath((event_id, judge)): InPath<(Uuid, UserId)>,
) -> Result<Response> {
    let mut tx = area.reading(&actor).await?;
    organised(&mut tx, &actor, event_id).await?;
    let dismissed = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                let dismissed = sqlx::query!(
                    "DELETE FROM judges WHERE event_id = $1 AND user_id = $2",
                    event_id,
                    judge.0
                )
                .execute(&mut **tx)
                .await?;
                if dismissed.rows_affected() == 0 {
                    Err(Problem::not_found())
                } else {
                    Ok(())
                }
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(dismissed)
}
