//! The events area: an event an organiser runs for a group they are in, and everything at it.
//!
//! The group's members see the event and register for it, each submitting a list, which is
//! kept as it stood when it was submitted and locked when the event starts, so the organiser
//! and the judges check the list that was played. The organiser pairs each round by the Swiss
//! system, someone at each table or the organiser records its result, and the standings follow
//! from the results. The organiser may enter a player who has no account, under the name and
//! with the list the player handed in. The organiser appoints judges for the event, who read
//! its registrations, lists, tables, results, and standings, each list read written in the
//! player's access log, and write nothing but rulings; a player calls a judge to their table,
//! the organiser and the judges are told, and a judge or the organiser resolves the call. The organiser may plan the event's Swiss rounds and its top cut, so that a client
//! can tell each player their chances of making the cut. An event's page follows its changes
//! live. Every text one person writes for
//! another to read passes moderation first. Public events, which anyone could find, wait until
//! they are decided on.

#![forbid(unsafe_code)]

mod entries;
mod judges;
mod live;
mod rounds;

use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_accounts::Accounts;
use riffle_service_channel::Channel;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Body, InPath, InQuery, bounded};
use riffle_service_kernel::{
    Actor, Database, Moderated, Problem, Result, Shown, Tx, UserData, UserId, Visible, db,
};
use riffle_service_limits::Limiter;
use riffle_service_lists::Lists;
use riffle_service_moderation::Moderation;
use riffle_service_social::Social;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

pub use entries::{NewEntry, Registration, Submission};
pub use judges::Judge;
pub use rounds::{Call, CallView, Resolution, Result as TableResult, Standing, TableView};

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "events";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// The kinds of shown text the area holds: an event's name, format, and game; the list a
/// player submits; and the ruling on a judge call.
pub const EVENT: &str = "events.event";
pub const LIST: &str = "events.list";
pub const RULING: &str = "events.ruling";

/// The kinds of event an organiser holds.
const KINDS: &[&str] = &["tournament", "league", "cube_night", "pod"];

/// The most letters an event's name has.
const NAME_MOST: usize = 200;

/// The most letters a game's id and a format's name have.
const GAME_MOST: usize = 40;
const FORMAT_MOST: usize = 60;

/// The most Swiss rounds an event plans, and the most players its top cut takes: more than the
/// largest open events play.
const ROUNDS_MOST: i32 = 20;
const CUT_MOST: i32 = 256;

/// The events area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Events {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    /// Where a judge's reading of a player's list is written down.
    accounts: Accounts,
    lists: Lists,
    social: Social,
    moderation: Moderation,
    /// What carries changes to the pages that follow an event. With none, the stream is refused.
    channel: Option<Channel>,
}

/// An event to hold.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewEvent {
    /// The group whose members see the event; the organiser must be in it.
    pub group_id: Uuid,
    /// The game played, such as `mtg`, up to forty letters.
    #[schema(min_length = 1, max_length = 40)]
    pub game_id: String,
    /// The format played, such as `modern`, up to sixty letters.
    #[schema(min_length = 1, max_length = 60)]
    pub format: String,
    /// `tournament`, `league`, `cube_night`, or `pod`.
    pub kind: String,
    /// The event's name, up to two hundred letters.
    #[schema(min_length = 1, max_length = 200)]
    pub name: String,
    /// When it starts.
    #[serde(with = "time::serde::rfc3339")]
    pub starts_at: OffsetDateTime,
    /// Its Swiss rounds and top cut, where the organiser plans them.
    #[serde(flatten)]
    pub plan: Plan,
}

/// What an organiser plans for an event: how many Swiss rounds, and how many players make the
/// top cut after them. Either may be left unsaid.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, ToSchema)]
pub struct Plan {
    /// The Swiss rounds, one to twenty.
    #[schema(minimum = 1, maximum = 20)]
    pub swiss_rounds: Option<i32>,
    /// How many players make the top cut, two to two hundred and fifty-six.
    #[schema(minimum = 2, maximum = 256)]
    pub top_cut: Option<i32>,
}

impl Plan {
    /// The plan, if its numbers are ones an event can play.
    fn checked(self) -> Result<Self> {
        if self
            .swiss_rounds
            .is_some_and(|rounds| !(1..=ROUNDS_MOST).contains(&rounds))
        {
            return Err(Problem::invalid(
                "events.rounds_out_of_range",
                "An event plans one to twenty Swiss rounds.",
            ));
        }
        if self
            .top_cut
            .is_some_and(|cut| !(2..=CUT_MOST).contains(&cut))
        {
            return Err(Problem::invalid(
                "events.cut_out_of_range",
                "A top cut takes two to two hundred and fifty-six players.",
            ));
        }
        Ok(self)
    }
}

/// An event, as its group's members see it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = GroupEvent)]
pub struct EventView {
    /// The event's id.
    pub event_id: Uuid,
    /// Who holds it.
    pub organiser_id: Uuid,
    /// The group whose members see it.
    pub group_id: Uuid,
    /// The game played.
    pub game_id: String,
    /// The format played.
    pub format: String,
    /// `tournament`, `league`, `cube_night`, or `pod`.
    pub kind: String,
    /// The event's name.
    pub name: String,
    /// When it starts.
    #[serde(with = "time::serde::rfc3339")]
    pub starts_at: OffsetDateTime,
    /// The Swiss rounds planned, if the organiser said.
    pub swiss_rounds: Option<i32>,
    /// How many players make the top cut, if the organiser said.
    pub top_cut: Option<i32>,
    /// `open` for registration, `running`, or `done`.
    pub state: String,
    /// `shown`, or `held` while its words wait for moderation, which only the organiser sees.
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
        accounts: Accounts,
        lists: Lists,
        social: Social,
        moderation: Moderation,
        channel: Option<Channel>,
    ) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                accounts,
                lists,
                social,
                moderation,
                channel,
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
            .routes(routes!(plan))
            .routes(routes!(recommended_plan))
            .routes(routes!(live::stream))
            .routes(routes!(start))
            .routes(routes!(finish))
            .routes(routes!(entries::register, entries::withdraw))
            .routes(routes!(entries::submit))
            .routes(routes!(entries::list_registrations, entries::enter))
            .routes(routes!(entries::remove_entry))
            .routes(routes!(judges::list_judges))
            .routes(routes!(judges::appoint, judges::dismiss))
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
        self.inner.social.enter_groups(&mut tx, actor.user).await?;
        Ok(tx)
    }
}

/// The event, if the transaction may read it.
async fn event(tx: &mut PgConnection, event_id: Uuid) -> Result<EventView> {
    sqlx::query_as!(
        EventView,
        r#"SELECT event_id, organiser_id, group_id, game_id, format, kind, name, starts_at,
                  swiss_rounds, top_cut, state, moderation,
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

/// Where a page of events starts: after this start and event.
type EventPosition = (OffsetDateTime, Uuid);

/// The events of the reader's groups and their own, soonest first.
#[utoipa::path(get, path = "/", tag = "events", params(PageRequest),
    responses((status = 200, body = Page<EventView>)))]
async fn list_events(
    State(area): State<Events>,
    actor: Actor,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<EventView>>> {
    let (starts, after) = page.after::<EventPosition>()?.unzip();
    let mut tx = area.reading(&actor).await?;
    let events = sqlx::query_as!(
        EventView,
        r#"SELECT event_id, organiser_id, group_id, game_id, format, kind, name, starts_at,
                  swiss_rounds, top_cut, state, moderation,
                  registered(event_id) AS "registered!",
                  (SELECT to_jsonb(r) - 'list_space' FROM registrations r
                   WHERE r.event_id = events.event_id AND r.user_id = kernel.acting_user())
                  AS "registration: sqlx::types::Json<Registration>"
           FROM events
           WHERE $1::timestamptz IS NULL OR (starts_at, event_id) > ($1, $2)
           ORDER BY starts_at, event_id LIMIT $3"#,
        starts,
        after,
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(Page::new(events, page.size(), |event| {
        (event.starts_at, event.event_id)
    })))
}

/// Hold an event for a group the reader is in, with its Swiss rounds and top cut if they are
/// planned. Its name, format, and game pass moderation before the group sees them.
#[utoipa::path(post, path = "/", tag = "events", params(Key), request_body = NewEvent,
    responses((status = 201, body = EventView)))]
async fn create_event(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    Body(new): Body<NewEvent>,
) -> Result<Response> {
    let name = bounded("name", &new.name, NAME_MOST)?.to_owned();
    let game = bounded("game_id", &new.game_id, GAME_MOST)?.to_owned();
    let format = bounded("format", &new.format, FORMAT_MOST)?.to_owned();
    let plan = new.plan.checked()?;
    if !KINDS.contains(&new.kind.as_str()) {
        return Err(Problem::invalid(
            "events.kind_unknown",
            "An event is a tournament, a league, a cube night, or a pod.",
        ));
    }
    let groups = area.inner.social.groups_of(actor.user).await?;
    if !groups.contains(&new.group_id) {
        return Err(Problem::not_found());
    }
    let (organiser, moderation) = (actor.user, area.inner.moderation.clone());
    let mut tx = area.reading(&actor).await?;
    let made = once(
        &mut tx,
        &actor,
        &key,
        new,
        StatusCode::CREATED,
        move |tx, new| {
            Box::pin(async move {
                let event_id = Uuid::now_v7();
                let text = shown_text(&name, &format, &game);
                let state = moderation
                    .gate(tx, organiser, EVENT, event_id, &text)
                    .await?
                    .as_str();
                sqlx::query!(
                    "INSERT INTO events (event_id, organiser_id, group_id, game_id, format, kind, name, starts_at, \
                     swiss_rounds, top_cut, moderation) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
                    event_id,
                    organiser.0,
                    new.group_id,
                    game,
                    format,
                    new.kind,
                    name,
                    new.starts_at,
                    plan.swiss_rounds,
                    plan.top_cut,
                    state
                )
                .execute(&mut **tx)
                .await?;
                event(tx, event_id).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(made)
}

/// The words of an event that others read, as moderation reads them.
fn shown_text(name: &str, format: &str, game: &str) -> String {
    format!("{name}\n{format}\n{game}")
}

/// An event the reader may see.
#[utoipa::path(get, path = "/{event_id}", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event.")), responses((status = 200, body = EventView)))]
async fn read_event(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
) -> Result<Json<EventView>> {
    let mut tx = area.reading(&actor).await?;
    Ok(Json(event(&mut tx, event_id).await?))
}

/// Plan the Swiss rounds and top cut of an event the reader organises, replacing what was
/// planned; either may be left unsaid. A plan changes until the event is done, and never to
/// fewer Swiss rounds than have been paired.
#[utoipa::path(put, path = "/{event_id}/plan", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), Key), request_body = Plan,
    responses((status = 200, body = EventView)))]
async fn plan(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath(event_id): InPath<Uuid>,
    Body(plan): Body<Plan>,
) -> Result<Response> {
    let plan = plan.checked()?;
    let mut tx = area.reading(&actor).await?;
    let found = organised(&mut tx, &actor, event_id).await?;
    let planned = once(
        &mut tx,
        &actor,
        &key,
        plan,
        StatusCode::OK,
        move |tx, plan| {
            Box::pin(async move {
                if found.state == "done" {
                    return Err(Problem::conflict(
                        "events.done",
                        "A finished event's plan no longer changes.",
                    ));
                }
                let paired = sqlx::query_scalar!(
                    r#"SELECT coalesce(max(round), 0) AS "paired!" FROM pairings
                       WHERE event_id = $1"#,
                    event_id
                )
                .fetch_one(&mut **tx)
                .await?;
                if plan.swiss_rounds.is_some_and(|rounds| rounds < paired) {
                    return Err(Problem::conflict(
                        "events.rounds_paired",
                        "An event plans no fewer Swiss rounds than it has paired.",
                    ));
                }
                sqlx::query!(
                    "UPDATE events SET swiss_rounds = $2, top_cut = $3 WHERE event_id = $1",
                    event_id,
                    plan.swiss_rounds,
                    plan.top_cut
                )
                .execute(&mut **tx)
                .await?;
                live::record(tx, event_id, live::Change::Event).await?;
                event(tx, event_id).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(planned)
}

/// What to recommend a plan for.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PlanAsked {
    /// How many players to plan for; those registered unless given.
    pub players: Option<u32>,
    /// Whether the event drafts again for its top cut, which some games plan for with fewer
    /// Swiss rounds and a larger cut.
    #[serde(default)]
    pub draft_playoff: bool,
}

/// The Swiss rounds and top cut an event's game's tournament rules recommend.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct RecommendedPlan {
    /// The players the plan is for.
    pub players: u32,
    /// The Swiss rounds; 0 when the game's rules are not known.
    pub swiss_rounds: u32,
    /// How many players make the top cut; empty for no cut.
    pub top_cut: Option<u32>,
    /// What kept the rules from giving a plan, in the core's problem format, such as a game
    /// whose tournament rules Riffle does not know; empty when nothing did.
    #[schema(value_type = Vec<Object>)]
    pub problems: Vec<riffle_core_api::Problem>,
}

/// The Swiss rounds and top cut the tournament rules of an event's game recommend for its
/// players, which its organiser may plan as they are or change.
#[utoipa::path(get, path = "/{event_id}/plan/recommended", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), PlanAsked),
    responses((status = 200, body = RecommendedPlan)))]
async fn recommended_plan(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
    InQuery(asked): InQuery<PlanAsked>,
) -> Result<Json<RecommendedPlan>> {
    let mut tx = area.reading(&actor).await?;
    let found = event(&mut tx, event_id).await?;
    let players = asked
        .players
        .unwrap_or_else(|| u32::try_from(found.registered).unwrap_or(u32::MAX));
    let plan = riffle_core_pairings::recommended_plan(&found.game_id, players, asked.draft_playoff);
    Ok(Json(RecommendedPlan {
        players,
        swiss_rounds: plan.rounds,
        top_cut: plan.cut,
        problems: plan.problems,
    }))
}

/// Start an event the reader organises: registration closes and every submitted list is
/// locked as it stands.
#[utoipa::path(post, path = "/{event_id}/start", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), Key), responses((status = 200, body = EventView)))]
async fn start(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath(event_id): InPath<Uuid>,
) -> Result<Response> {
    let mut tx = area.reading(&actor).await?;
    let found = organised(&mut tx, &actor, event_id).await?;
    let started = once(&mut tx, &actor, &key, (), StatusCode::OK, move |tx, ()| {
        Box::pin(async move {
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
            .execute(&mut **tx)
            .await?;
            sqlx::query!(
                "UPDATE events SET state = 'running' WHERE event_id = $1",
                event_id
            )
            .execute(&mut **tx)
            .await?;
            live::record(tx, event_id, live::Change::Event).await?;
            event(tx, event_id).await
        })
    })
    .await?;
    tx.commit().await?;
    Ok(started)
}

/// End an event the reader organises.
#[utoipa::path(post, path = "/{event_id}/finish", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), Key), responses((status = 200, body = EventView)))]
async fn finish(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath(event_id): InPath<Uuid>,
) -> Result<Response> {
    let mut tx = area.reading(&actor).await?;
    let found = organised(&mut tx, &actor, event_id).await?;
    let finished = once(&mut tx, &actor, &key, (), StatusCode::OK, move |tx, ()| {
        Box::pin(async move {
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
            .execute(&mut **tx)
            .await?;
            live::record(tx, event_id, live::Change::Event).await?;
            event(tx, event_id).await
        })
    })
    .await?;
    tx.commit().await?;
    Ok(finished)
}

#[async_trait]
impl UserData for Events {
    fn area(&self) -> &'static str {
        AREA
    }

    /// The events the user organised, their registrations with the lists they submitted, the
    /// events they judge, the tables they played at, and the judges they called.
    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let exported = sqlx::query_scalar!(
            r#"SELECT jsonb_build_object(
                'organised', (SELECT coalesce(jsonb_agg(to_jsonb(e) ORDER BY created_at), '[]')
                    FROM events e WHERE organiser_id = $1),
                'registrations', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'user_id' ORDER BY registered_at), '[]')
                    FROM registrations r WHERE user_id = $1),
                'entered', (SELECT coalesce(jsonb_agg(to_jsonb(r) ORDER BY event_id, registered_at), '[]')
                    FROM registrations r JOIN events e USING (event_id)
                    WHERE e.organiser_id = $1 AND r.player_name IS NOT NULL),
                'judging', (SELECT coalesce(jsonb_agg(to_jsonb(j) - 'user_id' ORDER BY appointed_at), '[]')
                    FROM judges j WHERE user_id = $1),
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

    /// The events the user organised go with everything at them, and so do their calls,
    /// appointments as a judge, and keys. A registration for an event that has not started
    /// goes; at an event that started, the player becomes a deleted player under an id of the
    /// event's own, which keeps their place in the tables and the standings and nothing of the
    /// list they submitted. On the calls they resolved they become no one.
    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        sqlx::query("DELETE FROM events WHERE organiser_id = $1")
            .bind(user.0)
            .execute(&mut *erasure)
            .await?;
        let started: Vec<Uuid> = sqlx::query_scalar(
            "SELECT event_id FROM registrations WHERE user_id = $1 AND locked_at IS NOT NULL",
        )
        .bind(user.0)
        .fetch_all(&mut *erasure)
        .await?;
        for event_id in started {
            let stand_in = Uuid::now_v7();
            sqlx::query(
                "UPDATE registrations SET user_id = $3, deleted = true, list_space = NULL, \
                 list_id = NULL, list_version = NULL, list_text = NULL, submitted_at = NULL, \
                 list_shown_id = NULL, list_moderation = NULL \
                 WHERE event_id = $1 AND user_id = $2",
            )
            .bind(event_id)
            .bind(user.0)
            .bind(stand_in)
            .execute(&mut *erasure)
            .await?;
            sqlx::query(
                "UPDATE pairings SET \
                 first_id = CASE WHEN first_id = $2 THEN $3 ELSE first_id END, \
                 second_id = CASE WHEN second_id = $2 THEN $3 ELSE second_id END, \
                 reported_by = CASE WHEN reported_by = $2 THEN NULL ELSE reported_by END \
                 WHERE event_id = $1 AND $2 IN (first_id, second_id)",
            )
            .bind(event_id)
            .bind(user.0)
            .bind(stand_in)
            .execute(&mut *erasure)
            .await?;
        }
        for statement in [
            "DELETE FROM registrations WHERE user_id = $1",
            "DELETE FROM judge_calls WHERE caller_id = $1",
            "DELETE FROM judges WHERE user_id = $1",
            "UPDATE judge_calls SET resolved_by = NULL WHERE resolved_by = $1",
            "UPDATE pairings SET reported_by = NULL WHERE reported_by = $1",
        ] {
            sqlx::query(statement)
                .bind(user.0)
                .execute(&mut *erasure)
                .await?;
        }
        Ok(db::delete_owned(erasure, &["outbox", "idempotency_keys"], user).await?)
    }
}

/// An event can be liked and commented on by those who may see it: its group's members.
#[async_trait]
impl Visible for Events {
    fn kinds(&self) -> &'static [&'static str] {
        &[EVENT]
    }

    async fn visible(&self, viewer: Option<&Actor>, _kind: &str, id: Uuid) -> Result<bool> {
        let Some(viewer) = viewer else {
            return Ok(false);
        };
        // Row-level security is the answer: an event the viewer may not see is not there.
        let mut tx = self.reading(viewer).await?;
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT FROM events WHERE event_id = $1 AND moderation = 'shown') AS "seen!""#,
            id
        )
        .fetch_one(&mut *tx)
        .await?)
    }
}

#[async_trait]
impl Moderated for Events {
    fn kinds(&self) -> &'static [&'static str] {
        &[EVENT, LIST, RULING]
    }

    async fn shown(&self, kind: &str, id: Uuid) -> Result<Option<Shown>> {
        let mut tx = self.inner.db.moderating().await?;
        let found = match kind {
            EVENT => sqlx::query!(
                r#"SELECT organiser_id AS "author!", name || E'\n' || format || E'\n' || game_id AS "text!"
                   FROM events WHERE event_id = $1"#,
                id
            )
            .fetch_optional(&mut *tx)
            .await?
            .map(|row| (row.author, row.text)),
            // A player the organiser entered is the organiser's text, name and list together.
            LIST => sqlx::query!(
                r#"SELECT CASE WHEN r.player_name IS NULL THEN r.user_id ELSE e.organiser_id END AS "author!",
                          coalesce(r.player_name || E'\n', '') || r.list_text AS "text!"
                   FROM registrations r JOIN events e USING (event_id)
                   WHERE r.list_shown_id = $1 AND r.list_text IS NOT NULL"#,
                id
            )
            .fetch_optional(&mut *tx)
            .await?
            .map(|row| (row.author, row.text)),
            RULING => sqlx::query!(
                r#"SELECT resolved_by AS "author!", resolution AS "text!" FROM judge_calls
                   WHERE call_id = $1 AND resolved_by IS NOT NULL AND resolution IS NOT NULL"#,
                id
            )
            .fetch_optional(&mut *tx)
            .await?
            .map(|row| (row.author, row.text)),
            _ => None,
        };
        Ok(found.map(|(author, text)| Shown {
            author: UserId(author),
            text,
        }))
    }

    async fn hide(&self, kind: &str, id: Uuid) -> Result<()> {
        self.moderate(kind, id, "hidden").await
    }

    async fn restore(&self, kind: &str, id: Uuid) -> Result<()> {
        self.moderate(kind, id, "shown").await
    }

    /// An event whose words were removed stays hidden: it is the organiser's to hold again.
    /// A removed list leaves the registration without one, and a player the organiser entered
    /// without their name; a removed ruling leaves the call resolved with nothing said.
    async fn remove(&self, kind: &str, id: Uuid) -> Result<()> {
        let mut tx = self.inner.db.moderating().await?;
        match kind {
            EVENT => {
                sqlx::query!(
                    "UPDATE events SET moderation = 'hidden' WHERE event_id = $1",
                    id
                )
                .execute(&mut *tx)
                .await?;
            }
            LIST => {
                sqlx::query!(
                    "UPDATE registrations SET list_space = NULL, list_id = NULL, list_version = NULL, \
                     list_text = NULL, submitted_at = NULL, list_shown_id = NULL, list_moderation = NULL, \
                     player_name = CASE WHEN player_name IS NOT NULL THEN '' END \
                     WHERE list_shown_id = $1",
                    id
                )
                .execute(&mut *tx)
                .await?;
            }
            RULING => {
                sqlx::query!(
                    "UPDATE judge_calls SET resolution = '', resolution_moderation = 'shown' WHERE call_id = $1",
                    id
                )
                .execute(&mut *tx)
                .await?;
            }
            _ => {}
        }
        Ok(tx.commit().await?)
    }
}

impl Events {
    async fn moderate(&self, kind: &str, id: Uuid, state: &str) -> Result<()> {
        let mut tx = self.inner.db.moderating().await?;
        match kind {
            EVENT => {
                sqlx::query!(
                    "UPDATE events SET moderation = $2 WHERE event_id = $1",
                    id,
                    state
                )
                .execute(&mut *tx)
                .await?;
            }
            LIST => {
                sqlx::query!(
                    "UPDATE registrations SET list_moderation = $2 WHERE list_shown_id = $1",
                    id,
                    state
                )
                .execute(&mut *tx)
                .await?;
            }
            RULING => {
                sqlx::query!(
                    "UPDATE judge_calls SET resolution_moderation = $2 WHERE call_id = $1",
                    id,
                    state
                )
                .execute(&mut *tx)
                .await?;
            }
            _ => {}
        }
        Ok(tx.commit().await?)
    }
}
