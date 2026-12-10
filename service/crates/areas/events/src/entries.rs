//! Registering for an event, and the list each player submits: kept as it stood when it was
//! submitted, and locked when the event starts. A player submits a list the service can read,
//! or shares one saved version of a list with the event by sending its text, which the
//! event's organiser and judges alone then read, once it has passed moderation. Each list a
//! judge reads is written in its player's access log. The organiser may also enter a player
//! who has no account, while the event is open, under the name and with the list the player
//! handed in; there is no way for anyone without an account to register themselves.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Body, InPath, InQuery, bounded};
use riffle_service_kernel::{Actor, Problem, Result, SpaceId, UserId};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::judges::judging;
use crate::live::{self, Change};
use crate::{Events, LIST, event, organised};

/// The most letters a list's or a version's id has.
const ID_MOST: usize = 100;

/// The most letters a shared list's text has: room for a cube of a thousand named cards.
const LIST_TEXT_MOST: usize = 100_000;

/// The most letters the name of a player the organiser enters has.
const PLAYER_NAME_MOST: usize = 100;

/// A list to submit.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(untagged)]
pub enum Submission {
    /// One saved version of a list, shared with the event as its text in the core's list
    /// format. Only the event's organiser and judges read it, and only the copy kept with the
    /// registration: the list itself stays as private as it was.
    Shared {
        /// The list's id, up to a hundred letters.
        #[schema(max_length = 100)]
        list_id: String,
        /// The version's id, up to a hundred letters.
        #[schema(max_length = 100)]
        version_id: String,
        /// The version's text, up to a hundred thousand letters.
        #[schema(max_length = 100000)]
        text: String,
    },
    /// A list the service can read, the player's own or one shared with them, whose latest
    /// version is kept.
    Readable {
        /// The space the list is in.
        space_id: SpaceId,
        /// The list's id, up to a hundred letters.
        #[schema(max_length = 100)]
        list_id: String,
    },
}

/// A player with no account, whom the organiser enters with the list they handed in.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewEntry {
    /// The player's name, on one line of up to a hundred letters.
    #[schema(min_length = 1, max_length = 100)]
    pub player_name: String,
    /// The list the player handed in, in the core's list format, up to a hundred thousand
    /// letters.
    #[schema(min_length = 1, max_length = 100000)]
    pub text: String,
}

/// A registration, with the list submitted, as the organiser and the judges check it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Registration {
    /// The player: a member's account, or, for a player the organiser entered or a deleted
    /// player, an id of the event's own.
    pub user_id: Uuid,
    /// The name the organiser entered a player with no account under, once moderation shows
    /// it, and to the organiser at once; empty for a member, and for an entry moderation
    /// removed.
    pub player_name: Option<String>,
    /// Whether this is a deleted player: one who erased their account after the event
    /// started, whose place stays and nothing of what they submitted.
    pub deleted: bool,
    /// When they registered.
    #[serde(with = "time::serde::rfc3339")]
    pub registered_at: OffsetDateTime,
    /// The list submitted, if one was.
    pub list_id: Option<String>,
    /// Its version.
    pub list_version: Option<String>,
    /// The list's text in the core's list format, as it stood when it was submitted. The
    /// organiser and the judges read it once it has passed moderation.
    pub list_text: Option<String>,
    /// `shown`, or `held` while the list waits for moderation or `hidden` by a decision,
    /// which only the player sees.
    pub list_moderation: Option<String>,
    /// The id moderation knows this submission of the list by, to report it with the kind
    /// `events.list`. Given wherever the list's text is.
    pub list_shown_id: Option<Uuid>,
    /// When the list was submitted.
    #[serde(with = "time::serde::rfc3339::option")]
    pub submitted_at: Option<OffsetDateTime>,
    /// When the list was locked, as the event started.
    #[serde(with = "time::serde::rfc3339::option")]
    pub locked_at: Option<OffsetDateTime>,
}

fn malformed() -> Problem {
    Problem::invalid(
        "events.list_malformed",
        "A shared list names its list and version, and its text reads as a list of the event's game.",
    )
}

fn closed() -> Problem {
    Problem::conflict(
        "events.registration_closed",
        "Registration has closed for this event.",
    )
}

/// Register the reader for an open event of a group they are in.
#[utoipa::path(put, path = "/{event_id}/registration", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), Key), responses((status = 204)))]
pub(crate) async fn register(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath(event_id): InPath<Uuid>,
) -> Result<Response> {
    let player = actor.user;
    let mut tx = area.reading(&actor).await?;
    let registered = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                if event(tx, event_id).await?.state != "open" {
                    return Err(closed());
                }
                sqlx::query!(
                    "INSERT INTO registrations (event_id, user_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
                    event_id,
                    player.0
                )
                .execute(&mut **tx)
                .await?;
                live::record(tx, event_id, Change::Registration).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(registered)
}

/// Withdraw the reader's registration while the event is open.
#[utoipa::path(delete, path = "/{event_id}/registration", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), Key), responses((status = 204)))]
pub(crate) async fn withdraw(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath(event_id): InPath<Uuid>,
) -> Result<Response> {
    let player = actor.user;
    let mut tx = area.reading(&actor).await?;
    let withdrawn = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                if event(tx, event_id).await?.state != "open" {
                    return Err(closed());
                }
                sqlx::query!(
                    "DELETE FROM registrations WHERE event_id = $1 AND user_id = $2",
                    event_id,
                    player.0
                )
                .execute(&mut **tx)
                .await?;
                live::record(tx, event_id, Change::Registration).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(withdrawn)
}

/// Submit the list the reader will play, as it stands now. It can be submitted again until
/// the event starts. Its text passes moderation before the organiser reads it.
#[utoipa::path(put, path = "/{event_id}/registration/list", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), Key), request_body = Submission,
    responses((status = 204)))]
pub(crate) async fn submit(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath(event_id): InPath<Uuid>,
    Body(submission): Body<Submission>,
) -> Result<Response> {
    let game = {
        let mut tx = area.reading(&actor).await?;
        event(&mut tx, event_id).await?.game_id
    };
    let (space, list_id, version_id, text) = match &submission {
        Submission::Shared {
            list_id,
            version_id,
            text,
        } => {
            let list_id = bounded("list_id", list_id, ID_MOST)?;
            let version_id = bounded("version_id", version_id, ID_MOST)?;
            let text = bounded("text", text, LIST_TEXT_MOST)?;
            if riffle_core_lists::parse(&game, text).entries.is_empty() {
                return Err(malformed());
            }
            (
                actor.space,
                list_id.to_owned(),
                version_id.to_owned(),
                text.to_owned(),
            )
        }
        Submission::Readable { space_id, list_id } => {
            let list_id = bounded("list_id", list_id, ID_MOST)?;
            let version = area
                .inner
                .lists
                .submitted(&actor, *space_id, list_id)
                .await?
                .ok_or_else(|| {
                    Problem::invalid(
                        "events.list_unreadable",
                        "The list is not one you can read, or it has no version.",
                    )
                })?;
            (
                *space_id,
                list_id.to_owned(),
                version.version_id,
                version.text,
            )
        }
    };
    let (player, moderation) = (actor.user, area.inner.moderation.clone());
    let mut tx = area.reading(&actor).await?;
    let submitted = once(
        &mut tx,
        &actor,
        &key,
        submission,
        StatusCode::NO_CONTENT,
        move |tx, _submission| {
            Box::pin(async move {
                let shown_id = Uuid::now_v7();
                let state = moderation
                    .gate(tx, player, LIST, shown_id, &text)
                    .await?
                    .as_str();
                let submitted = sqlx::query!(
                    "UPDATE registrations SET list_space = $3, list_id = $4, list_version = $5, list_text = $6, \
                     list_shown_id = $7, list_moderation = $8, submitted_at = now() \
                     WHERE event_id = $1 AND user_id = $2 AND locked_at IS NULL",
                    event_id,
                    player.0,
                    space.0,
                    list_id,
                    version_id,
                    text,
                    shown_id,
                    state
                )
                .execute(&mut **tx)
                .await?;
                if submitted.rows_affected() == 0 {
                    return Err(closed());
                }
                live::record(tx, event_id, Change::Registration).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(submitted)
}

/// Which registrations of an event to read.
enum Which {
    One(Uuid),
    After(Option<(OffsetDateTime, Uuid)>, i64),
}

/// An event's registrations as the reader may see them, first registered first: a list's
/// text, and an entered player's name, once moderation shows them, and to their author at
/// once.
async fn registrations(
    tx: &mut PgConnection,
    event_id: Uuid,
    which: Which,
) -> Result<Vec<Registration>> {
    let (one, (at, after), most) = match which {
        Which::One(player) => (Some(player), (None, None), 1),
        Which::After(position, most) => (None, position.unzip(), most),
    };
    Ok(sqlx::query_as!(
        Registration,
        r#"SELECT user_id,
                  CASE WHEN list_moderation = 'shown' OR organiser_of(event_id) THEN player_name END
                  AS player_name,
                  deleted, registered_at, list_id, list_version,
                  CASE WHEN list_moderation = 'shown' OR user_id = kernel.acting_user()
                       OR (player_name IS NOT NULL AND organiser_of(event_id)) THEN list_text END
                  AS list_text,
                  list_moderation,
                  CASE WHEN list_moderation = 'shown' OR user_id = kernel.acting_user()
                       OR (player_name IS NOT NULL AND organiser_of(event_id)) THEN list_shown_id END
                  AS list_shown_id,
                  submitted_at, locked_at
           FROM registrations
           WHERE event_id = $1 AND ($2::uuid IS NULL OR user_id = $2)
             AND ($3::timestamptz IS NULL OR (registered_at, user_id) > ($3, $4))
           ORDER BY registered_at, user_id LIMIT $5"#,
        event_id,
        one,
        at,
        after,
        most
    )
    .fetch_all(tx)
    .await?)
}

/// Where a page of registrations starts: after this moment and player.
type RegistrationPosition = (OffsetDateTime, Uuid);

/// Everyone registered for an event the reader organises or judges, first registered first,
/// with the lists they submitted that have passed moderation, to check them. Each member's
/// list a judge reads here is written in that member's access log.
#[utoipa::path(get, path = "/{event_id}/registrations", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), PageRequest),
    responses((status = 200, body = Page<Registration>)))]
pub(crate) async fn list_registrations(
    State(area): State<Events>,
    actor: Actor,
    InPath(event_id): InPath<Uuid>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<Registration>>> {
    let position = page.after::<RegistrationPosition>()?;
    let mut tx = area.reading(&actor).await?;
    let found = judging(&mut tx, &actor, event_id).await?;
    let listed = registrations(&mut tx, event_id, Which::After(position, page.size() + 1)).await?;
    tx.commit().await?;
    if found.organiser_id != actor.user.0 {
        let action = format!("GET /v1/events/{event_id}/registrations");
        let read = listed
            .iter()
            .take(usize::try_from(page.size()).unwrap_or(usize::MAX));
        for registration in read.filter(|registration| {
            registration.list_text.is_some()
                && registration.player_name.is_none()
                && !registration.deleted
                && registration.user_id != actor.user.0
        }) {
            area.inner
                .accounts
                .record_judge_access(actor.user, UserId(registration.user_id), &action)
                .await?;
        }
    }
    Ok(Json(Page::new(listed, page.size(), |registration| {
        (registration.registered_at, registration.user_id)
    })))
}

/// Enter a player with no account for an open event the reader organises, under the name
/// and with the list the player handed in. The name and the list pass moderation together,
/// as the organiser's text, before anyone else reads them.
#[utoipa::path(post, path = "/{event_id}/registrations", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."), Key), request_body = NewEntry,
    responses((status = 201, body = Registration)))]
pub(crate) async fn enter(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath(event_id): InPath<Uuid>,
    Body(entry): Body<NewEntry>,
) -> Result<Response> {
    let name = bounded("player_name", &entry.player_name, PLAYER_NAME_MOST)?.to_owned();
    if name.contains('\n') {
        return Err(Problem::field_malformed("player_name").with("length_most", PLAYER_NAME_MOST));
    }
    let text = bounded("text", &entry.text, LIST_TEXT_MOST)?.to_owned();
    let (organiser, moderation) = (actor.user, area.inner.moderation.clone());
    let mut tx = area.reading(&actor).await?;
    let found = organised(&mut tx, &actor, event_id).await?;
    if riffle_core_lists::parse(&found.game_id, &text)
        .entries
        .is_empty()
    {
        return Err(malformed());
    }
    let entered = once(
        &mut tx,
        &actor,
        &key,
        entry,
        StatusCode::CREATED,
        move |tx, _entry| {
            Box::pin(async move {
                if event(tx, event_id).await?.state != "open" {
                    return Err(closed());
                }
                let (player, shown_id) = (Uuid::now_v7(), Uuid::now_v7());
                let state = moderation
                    .gate(tx, organiser, LIST, shown_id, &format!("{name}\n{text}"))
                    .await?
                    .as_str();
                sqlx::query!(
                    "INSERT INTO registrations (event_id, user_id, player_name, list_text, list_shown_id, \
                     list_moderation, submitted_at) VALUES ($1, $2, $3, $4, $5, $6, now())",
                    event_id,
                    player,
                    name,
                    text,
                    shown_id,
                    state
                )
                .execute(&mut **tx)
                .await?;
                live::record(tx, event_id, Change::Registration).await?;
                registrations(tx, event_id, Which::One(player))
                    .await?
                    .pop()
                    .ok_or_else(Problem::not_found)
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(entered)
}

/// Take back the entry of a player with no account, while the event the reader organises is
/// open.
#[utoipa::path(delete, path = "/{event_id}/entries/{player_id}", tag = "events",
    params(("event_id" = Uuid, Path, description = "The event."),
        ("player_id" = Uuid, Path, description = "The entered player's id."), Key),
    responses((status = 204)))]
pub(crate) async fn remove_entry(
    State(area): State<Events>,
    actor: Actor,
    key: Key,
    InPath((event_id, player)): InPath<(Uuid, Uuid)>,
) -> Result<Response> {
    let mut tx = area.reading(&actor).await?;
    organised(&mut tx, &actor, event_id).await?;
    let removed = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                if event(tx, event_id).await?.state != "open" {
                    return Err(closed());
                }
                let removed = sqlx::query!(
                    "DELETE FROM registrations WHERE event_id = $1 AND user_id = $2 AND player_name IS NOT NULL",
                    event_id,
                    player
                )
                .execute(&mut **tx)
                .await?;
                if removed.rows_affected() == 0 {
                    return Err(Problem::not_found());
                }
                live::record(tx, event_id, Change::Registration).await
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(removed)
}
