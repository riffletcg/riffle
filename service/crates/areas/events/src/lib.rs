//! The events area: an event an organiser runs for a group they are in, and everything at it.
//!
//! The group's members see the event and register for it, each submitting a list, which is
//! kept as it stood when it was submitted and locked when the event starts, so a judge checks
//! the list that was played. The organiser pairs each round by the Swiss system, someone at
//! each table or the organiser records its result, and the standings follow from the results.
//! A player calls a judge to their table, and the organiser is told. Public events, which
//! anyone could find, wait until they are decided on.

#![forbid(unsafe_code)]

mod entries;
mod rounds;

use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::request::{Body, InPath};
use riffle_service_kernel::{
    Actor, Database, Moderated, Problem, Result, Shown, Tx, UserData, UserId, db,
};
use riffle_service_limits::Limiter;
use riffle_service_lists::Lists;
use riffle_service_moderation::{Moderation, Verdict};
use riffle_service_notifications::Notifications;
use riffle_service_social::Social;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

pub use entries::{Registration, Submission};
pub use rounds::{Call, CallView, Resolution, Result as TableResult, Standing, TableView};

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "events";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// The kind of shown text the area holds: an event's name.
pub const EVENT: &str = "events.event";

/// The kind of notice a judge call sends the organiser.
pub const JUDGE_CALLED: &str = "events.judge_called";

/// The events area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Events {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    lists: Lists,
    social: Social,
    moderation: Moderation,
    notifications: Notifications,
}

/// An event to hold.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewEvent {
    /// The group whose members see the event; the organiser must be in it.
    pub group_id: Uuid,
    pub game_id: String,
    pub format: String,
    /// `tournament`, `league`, `cube_night`, or `pod`.
    pub kind: String,
    pub name: String,
    #[serde(with = "time::serde::rfc3339")]
    pub starts_at: OffsetDateTime,
}

/// An event, as its group's members see it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = GroupEvent)]
pub struct EventView {
    pub event_id: Uuid,
    pub organiser_id: Uuid,
    pub group_id: Uuid,
    pub game_id: String,
    pub format: String,
    pub kind: String,
    pub name: String,
    #[serde(with = "time::serde::rfc3339")]
    pub starts_at: OffsetDateTime,
    /// `open` for registration, `running`, or `done`.
    pub state: String,
    /// `shown`, or `held` while the name waits for moderation, which only the organiser sees.
    pub moderation: String,
    /// How many have registered.
    pub registered: i64,
    /// The reader's own registration, with the list they submitted, if they registered.
    #[schema(value_type = Option<Registration>)]
    pub registration: Option<sqlx::types::Json<Registration>>,
}

impl Events {
    /// The area over a database.
    pub fn new(
        database: &DatabaseSettings,
        lists: Lists,
        social: Social,
        moderation: Moderation,
        notifications: Notifications,
    ) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                lists,
                social,
                moderation,
                notifications,
            }),
        })
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// The area's routes, to be served under `/v1/events`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(list_events, create_event))
            .routes(routes!(read_event))
            .routes(routes!(start))
            .routes(routes!(finish))
            .routes(routes!(entries::register, entries::withdraw))
            .routes(routes!(entries::submit))
            .routes(routes!(entries::list_registrations))
            .routes(routes!(rounds::pair_round))
            .routes(routes!(rounds::read_round))
            .routes(routes!(rounds::report))
            .routes(routes!(rounds::standings_of))
            .routes(routes!(rounds::list_calls, rounds::call_judge))
            .routes(routes!(rounds::resolve_call))
            .with_state(self.clone())
    }

    /// A transaction acting for the reader, which sees the events of the groups they are in.
    async fn reading(&self, actor: &Actor) -> Result<Tx> {
        let mut tx = self.inner.db.acting_as(actor).await?;
        let groups = self.inner.social.groups_of(actor.user).await?;
        db::in_groups(&mut tx, &groups).await?;
        Ok(tx)
    }
}

/// The event, if the transaction may read it.
async fn event(tx: &mut PgConnection, event_id: Uuid) -> Result<EventView> {
    sqlx::query_as!(
        EventView,
        r#"SELECT event_id, organiser_id, group_id, game_id, format, kind, name, starts_at, state, moderation,
                  registered(event_id) AS "registered!",
                  (SELECT to_jsonb(r) - 'list_space' FROM registrations r
                   WHERE r.event_id = events.event_id AND r.user_id = kernel.acting_user())
                  AS "registration: sqlx::types::Json<Registration>"
           FROM events WHERE event_id = $1"#,
        event_id
    )
    .fetch_optional(tx)
    .await?
    .ok_or_else(Problem::not_found)
}

/// The event, if the reader organises it.
async fn organised(tx: &mut PgConnection, actor: &Actor, event_id: Uuid) -> Result<EventView> {
    let found = event(tx, event_id).await?;
    if found.organiser_id == actor.user.0 {
        Ok(found)
    } else {
        Err(Problem::forbidden())
    }
}

/// The events of the reader's groups and their own, soonest first.
#[utoipa::path(get, path = "/events", tag = "events", responses((status = 200, body = [EventView])))]
async fn list_events(State(area): State<Events>, actor: Actor) -> Result<Json<Vec<EventView>>> {
    let mut tx = area.reading(&actor).await?;
    let events = sqlx::query_as!(
        EventView,
        r#"SELECT event_id, organiser_id, group_id, game_id, format, kind, name, starts_at, state, moderation,
                  registered(event_id) AS "registered!",
                  (SELECT to_jsonb(r) - 'list_space' FROM registrations r
                   WHERE r.event_id = events.event_id AND r.user_id = kernel.acting_user())
                  AS "registration: sqlx::types::Json<Registration>"
           FROM events ORDER BY starts_at, event_id LIMIT 100"#
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(events))
}

/// Hold an event for a group the reader is in. Its name passes moderation before the group
/// sees it.
#[utoipa::path(post, path = "/events", tag = "events", request_body = NewEvent,
    responses((status = 201, body = EventView)))]
async fn create_event(
    State(area): State<Events>,
    actor: Actor,
    Body(new): Body<NewEvent>,
) -> Result<(StatusCode, Json<EventView>)> {
    let name = new.name.trim();
    if name.is_empty() || name.chars().count() > 200 {
        return Err(Problem::invalid(
            "events.name_malformed",
            "An event has a name of up to two hundred letters.",
        ));
    }
    let groups = area.inner.social.groups_of(actor.user).await?;
    if !groups.contains(&new.group_id) {
        return Err(Problem::not_found());
    }
    let event_id = Uuid::now_v7();
    let verdict = area
        .inner
        .moderation
        .check(actor.user, EVENT, event_id, name)
        .await?;
    let mut tx = area.reading(&actor).await?;
    let made = sqlx::query!(
        "INSERT INTO events (event_id, organiser_id, group_id, game_id, format, kind, name, starts_at, moderation) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        event_id,
        actor.user.0,
        new.group_id,
        new.game_id,
        new.format,
        new.kind,
        name,
        new.starts_at,
        if verdict == Verdict::Held {
            "held"
        } else {
            "shown"
        }
    )
    .execute(&mut *tx)
    .await;
    if let Err(sqlx::Error::Database(error)) = &made
        && error.code().as_deref() == Some("23514")
    {
        return Err(Problem::invalid(
            "events.kind_unknown",
            "An event is a tournament, a league, a cube night, or a pod.",
        ));
    }
    made?;
    let created = event(&mut tx, event_id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(created)))
}

/// An event the reader may see.
#[utoipa::path(get, path = "/events/{event_id}", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), responses((status = 200, body = EventView)))]
async fn read_event(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
) -> Result<Json<EventView>> {
    let mut tx = area.reading(&actor).await?;
    Ok(Json(event(&mut tx, event_id).await?))
}

/// Start an event the reader organises: registration closes and every submitted list is
/// locked as it stands.
#[utoipa::path(post, path = "/events/{event_id}/start", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), responses((status = 200, body = EventView)))]
async fn start(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
) -> Result<Json<EventView>> {
    let mut tx = area.reading(&actor).await?;
    let found = organised(&mut tx, &actor, event_id).await?;
    if found.state != "open" || found.registered < 2 {
        return Err(Problem::conflict(
            "events.cannot_start",
            "An event starts once, with two or more registered.",
        ));
    }
    sqlx::query!(
        "UPDATE registrations SET locked_at = now() WHERE event_id = $1",
        event_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE events SET state = 'running' WHERE event_id = $1",
        event_id
    )
    .execute(&mut *tx)
    .await?;
    let started = event(&mut tx, event_id).await?;
    tx.commit().await?;
    Ok(Json(started))
}

/// End an event the reader organises.
#[utoipa::path(post, path = "/events/{event_id}/finish", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), responses((status = 200, body = EventView)))]
async fn finish(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
) -> Result<Json<EventView>> {
    let mut tx = area.reading(&actor).await?;
    let found = organised(&mut tx, &actor, event_id).await?;
    if found.state != "running" {
        return Err(Problem::conflict(
            "events.not_running",
            "Only a running event can end.",
        ));
    }
    sqlx::query!(
        "UPDATE events SET state = 'done' WHERE event_id = $1",
        event_id
    )
    .execute(&mut *tx)
    .await?;
    let finished = event(&mut tx, event_id).await?;
    tx.commit().await?;
    Ok(Json(finished))
}

#[async_trait]
impl UserData for Events {
    fn area(&self) -> &'static str {
        AREA
    }

    /// The events the user organised, their registrations with the lists they submitted, the
    /// tables they played at, and the judges they called.
    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let exported = sqlx::query_scalar!(
            r#"SELECT jsonb_build_object(
                'organised', (SELECT coalesce(jsonb_agg(to_jsonb(e) ORDER BY created_at), '[]')
                    FROM events e WHERE organiser_id = $1),
                'registrations', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'user_id' ORDER BY registered_at), '[]')
                    FROM registrations r WHERE user_id = $1),
                'tables', (SELECT coalesce(jsonb_agg(to_jsonb(p) ORDER BY event_id, round), '[]')
                    FROM pairings p WHERE $1 IN (first_id, second_id)),
                'judge_calls', (SELECT coalesce(jsonb_agg(to_jsonb(c) - 'caller_id' ORDER BY called_at), '[]')
                    FROM judge_calls c WHERE caller_id = $1)
            ) AS "exported!""#,
            user.0
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    /// The events the user organised go with everything at them, and so do their
    /// registrations and calls; at other people's tables they become no one.
    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        for statement in [
            "DELETE FROM events WHERE organiser_id = $1",
            "DELETE FROM registrations WHERE user_id = $1",
            "DELETE FROM judge_calls WHERE caller_id = $1",
            "UPDATE pairings SET first_id = NULL WHERE first_id = $1",
            "UPDATE pairings SET second_id = NULL WHERE second_id = $1",
            "UPDATE pairings SET reported_by = NULL WHERE reported_by = $1",
        ] {
            sqlx::query(statement)
                .bind(user.0)
                .execute(&mut *erasure)
                .await?;
        }
        Ok(())
    }
}

#[async_trait]
impl Moderated for Events {
    fn kinds(&self) -> &'static [&'static str] {
        &[EVENT]
    }

    async fn shown(&self, _kind: &str, id: Uuid) -> Result<Option<Shown>> {
        let mut tx = self.inner.db.moderating().await?;
        let found = sqlx::query!(
            "SELECT organiser_id, name FROM events WHERE event_id = $1",
            id
        )
        .fetch_optional(&mut *tx)
        .await?;
        Ok(found.map(|row| Shown {
            author: UserId(row.organiser_id),
            text: row.name,
        }))
    }

    async fn hide(&self, _kind: &str, id: Uuid) -> Result<()> {
        self.moderate(id, "hidden").await
    }

    async fn restore(&self, _kind: &str, id: Uuid) -> Result<()> {
        self.moderate(id, "shown").await
    }

    /// An event whose name was removed stays hidden: it is the organiser's to rename.
    async fn remove(&self, _kind: &str, id: Uuid) -> Result<()> {
        self.moderate(id, "hidden").await
    }
}

impl Events {
    async fn moderate(&self, id: Uuid, state: &str) -> Result<()> {
        let mut tx = self.inner.db.moderating().await?;
        sqlx::query!(
            "UPDATE events SET moderation = $2 WHERE event_id = $1",
            id,
            state
        )
        .execute(&mut *tx)
        .await?;
        Ok(tx.commit().await?)
    }
}
