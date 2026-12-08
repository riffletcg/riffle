//! The metagame area: the events of the data release, the lists played at them with each
//! one's archetype, and their lines, read-only, and the pages of a player known by the
//! release's pseudonym.
//!
//! The release names no player: `player_id` is a keyed pseudonym the platform made, so a
//! player's page gathers their results without saying who they are. A player's handle at the
//! source is shown beside the pseudonym only where the accounts area's private players
//! release lets it be: its source lets handles be shown, staff have not hidden it, and no
//! claim of it hides it. Where a user's verified claim decides for the handle, the handle
//! links to that user's profile, while anyone may see it and the reader has not blocked them,
//! so the pages that name players read who is asking when someone is signed in. Every answer
//! names the release it was read from, as the catalog's do.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::sync::Arc;

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use riffle_service_accounts::{Accounts, ShownHandle};
use riffle_service_catalog::{moderated, released};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{InPath, InQuery};
use riffle_service_kernel::{Actor, Database, Problem, Result, UserId, db};
use riffle_service_limits::Limiter;
use riffle_service_moderation::Moderation;
use riffle_service_releases::{self as releases, Bucket, Dataset, LATEST, Loaded, Table};
use riffle_service_social::Social;
use serde::{Deserialize, Serialize};
use sqlx::migrate::Migrator;
use time::Date;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "metagame";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// The metagame dataset of the releases.
pub const METAGAME: Dataset = Dataset {
    name: "metagame",
    channel: LATEST,
    area: AREA,
    tables: &[
        Table::plain("events"),
        Table::plain("lists"),
        Table::plain("entries"),
        Table::plain("archetypes"),
    ],
};

/// The metagame area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Metagame {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    load: Database,
    accounts: Accounts,
    moderation: Moderation,
    social: Social,
}

// A day as `YYYY-MM-DD`.
time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// An event of the release.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Event {
    /// The event's id, the same in every release.
    pub event_id: String,
    /// The event's name, as its organiser gave it.
    pub name: String,
    /// The format played.
    pub format: String,
    /// What kind of event it was, such as `challenge` or `league`.
    pub kind: String,
    /// The day it was played, as `YYYY-MM-DD`.
    #[serde(with = "day")]
    #[schema(value_type = String, format = Date)]
    pub date: Date,
    /// How many played, where the results say.
    pub players: Option<i32>,
    /// Where the event's results were published.
    pub url: String,
    /// The source the release read the results from.
    pub source: String,
}

/// An event with the lists played at it, best placed first.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = MetagameEvent)]
pub struct EventView {
    /// The release read from.
    pub release: String,
    /// The event.
    pub event: Event,
    /// The lists played at it, best placed first.
    pub lists: Vec<Placed>,
}

/// A list as it placed at an event.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Placed {
    /// The list's id, the same in every release.
    pub list_id: String,
    /// The event it was played at.
    pub event_id: String,
    /// What kind of list it is, such as `deck`.
    pub kind: String,
    /// The player's pseudonym, the same for one player across events.
    pub player_id: Option<String>,
    /// The player's handle at the source, where it may be shown.
    pub handle: Option<String>,
    /// The handle of the Riffle profile the shown handle links to: that of the user whose
    /// verified claim decides for it, while their profile is public and the reader has not
    /// blocked them.
    pub profile: Option<String>,
    /// The list's archetype, where the release labels it with one.
    pub archetype: Option<String>,
    /// Where it placed, 1 for the winner, where the results say.
    pub rank: Option<i32>,
    /// Its matches won, where the results say.
    pub wins: Option<i32>,
    /// Its matches lost, where the results say.
    pub losses: Option<i32>,
    /// Its matches drawn, where the results say.
    pub draws: Option<i32>,
}

/// One line of a list.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Line {
    /// The part of the list it is in, such as `main` or `side`.
    pub section: String,
    /// Its place in the section, from 1.
    pub line: i32,
    /// The name as the list gave it.
    pub name: String,
    /// How many copies.
    pub qty: i32,
    /// The catalog's item the name is, when the release could tell which.
    pub item_id: Option<String>,
}

/// A list of an event, with its lines.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ListView {
    /// The release read from.
    pub release: String,
    /// The list, as it placed.
    pub list: Placed,
    /// Its lines, by section and place.
    pub entries: Vec<Line>,
}

/// A player's results, newest event first, under their pseudonym.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = MetagamePlayer)]
pub struct PlayerView {
    /// The release read from.
    pub release: String,
    /// The player's pseudonym.
    pub player_id: String,
    /// The player's handle at the source, where it may be shown.
    pub handle: Option<String>,
    /// The handle of the Riffle profile the shown handle links to, as on each list.
    pub profile: Option<String>,
    /// Their lists, newest event first.
    pub lists: Vec<Placed>,
}

impl Metagame {
    /// The area over a database, asking the accounts area which handles may be shown,
    /// moderation which handles staff hid, and social which profiles a handle may link to.
    pub fn new(
        database: &DatabaseSettings,
        accounts: Accounts,
        moderation: Moderation,
        social: Social,
    ) -> std::result::Result<Self, String> {
        let connect = |role: &str| {
            Database::connect(database, role).map_err(|error| format!("{role}: {error}"))
        };
        Ok(Self {
            inner: Arc::new(Inner {
                db: connect(&db::runtime_role(AREA))?,
                load: connect(db::RELEASE_LOAD)?,
                accounts,
                moderation,
                social,
            }),
        })
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// The area's routes, to be served under `/v1/metagame`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(list_events))
            .routes(routes!(read_event))
            .routes(routes!(read_list))
            .routes(routes!(read_player))
            .with_state(self.clone())
    }

    /// The metagame release being served, or a refusal saying none is loaded yet.
    pub async fn served(&self) -> Result<String> {
        releases::served(self.inner.db.pool(), &METAGAME).await
    }

    /// Load a version of the metagame dataset from a bucket of releases and serve it. With no
    /// version named, the latest is loaded.
    pub async fn load(&self, bucket: &Bucket, version: Option<&str>) -> Result<Loaded> {
        releases::load(&self.inner.load, &METAGAME, bucket, version).await
    }
}

/// A game's events, newest first.
#[utoipa::path(get, path = "/games/{game}/events", tag = "metagame",
    params(("game" = String, Path, description = "The game."), PageRequest),
    responses((status = 200, body = Page<Event>)))]
async fn list_events(
    State(area): State<Metagame>,
    request: HeaderMap,
    InPath(game): InPath<String>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Response> {
    let release = area.served().await?;
    let after: Option<(String, String)> = page.after()?;
    let (on, event) = after.unzip();
    let on = on
        .map(|on| Date::parse(&on, &time::format_description::well_known::Iso8601::DATE))
        .transpose()
        .map_err(|_| {
            Problem::invalid(
                "request.page_token_invalid",
                "The page token is not one this list gave.",
            )
        })?;
    let events = sqlx::query_as!(
        Event,
        "SELECT event_id, name, format, kind, date, players, url, source FROM events \
         WHERE release = $1 AND game_id = $2 AND ($3::date IS NULL OR (date, event_id) < ($3, $4)) \
         ORDER BY date DESC, event_id DESC LIMIT $5",
        release,
        game,
        on,
        event,
        page.size() + 1
    )
    .fetch_all(area.inner.db.pool())
    .await?;
    let page = Page::new(events, page.size(), |event: &Event| {
        (event.date.to_string(), event.event_id.clone())
    });
    Ok(released(&release, &request, page))
}

/// Whose lists to read: an event's or a player's.
enum Of<'a> {
    Event(&'a str),
    Player(&'a str),
}

/// The lists of the release played at an event or by a player, newest event first and best
/// placed first, as a reader is shown them.
async fn placed(
    area: &Metagame,
    reader: Option<&Actor>,
    release: &str,
    game: &str,
    of: Of<'_>,
) -> Result<Vec<Placed>> {
    let (event, player) = match of {
        Of::Event(event) => (Some(event), None),
        Of::Player(player) => (None, Some(player)),
    };
    let mut lists = sqlx::query_as!(
        Placed,
        "SELECT l.list_id, l.event_id, l.kind, l.player_id, NULL::text AS \"handle?\", NULL::text AS \"profile?\", a.archetype AS \"archetype?\", l.rank, l.wins, l.losses, l.draws \
         FROM lists l JOIN events e ON e.release = l.release AND e.event_id = l.event_id \
         LEFT JOIN archetypes a ON a.release = l.release AND a.list_id = l.list_id \
         WHERE l.release = $1 AND l.game_id = $2 AND ($3::text IS NULL OR l.event_id = $3) \
           AND ($4::text IS NULL OR l.player_id = $4) \
         ORDER BY e.date DESC, l.event_id, l.rank NULLS LAST, l.list_id",
        release,
        game,
        event,
        player
    )
    .fetch_all(area.inner.db.pool())
    .await?;
    area.name(reader, &mut lists).await?;
    Ok(lists)
}

impl Metagame {
    /// The handles of the players given that may be shown, by pseudonym.
    async fn handles(&self, players: Vec<String>) -> Result<BTreeMap<String, ShownHandle>> {
        if players.is_empty() {
            return Ok(BTreeMap::new());
        }
        let hidden = self.inner.moderation.hidden_handles().await?;
        self.inner.accounts.shown_handles(&players, &hidden).await
    }

    /// Give each list its player's handle, where it may be shown, and the profile it links
    /// to, unless the reader blocked its owner.
    async fn name(&self, reader: Option<&Actor>, lists: &mut [Placed]) -> Result<()> {
        let players = lists
            .iter()
            .filter_map(|list| list.player_id.clone())
            .collect();
        let handles = self.handles(players).await?;
        let claimants: Vec<UserId> = handles
            .values()
            .filter_map(|shown| shown.claimant)
            .collect();
        let profiles = self
            .inner
            .social
            .public_handles(&claimants, reader.map(|reader| reader.user))
            .await?;
        for list in lists {
            let shown = list
                .player_id
                .as_ref()
                .and_then(|player| handles.get(player));
            list.handle = shown.map(|shown| shown.handle.clone());
            list.profile = shown
                .and_then(|shown| shown.claimant)
                .and_then(|claimant| profiles.get(&claimant).cloned());
        }
        Ok(())
    }
}

/// An event with the lists played at it.
#[utoipa::path(get, path = "/games/{game}/events/{event_id}", tag = "metagame",
    params(("game" = String, Path, description = "The game."), ("event_id" = String, Path, description = "The event.")),
    responses((status = 200, body = EventView)))]
async fn read_event(
    State(area): State<Metagame>,
    reader: Option<Actor>,
    request: HeaderMap,
    InPath((game, event_id)): InPath<(String, String)>,
) -> Result<Response> {
    let release = area.served().await?;
    let event = sqlx::query_as!(
        Event,
        "SELECT event_id, name, format, kind, date, players, url, source FROM events \
         WHERE release = $1 AND game_id = $2 AND event_id = $3",
        release,
        game,
        event_id
    )
    .fetch_optional(area.inner.db.pool())
    .await?
    .ok_or_else(Problem::not_found)?;
    let lists = placed(
        &area,
        reader.as_ref(),
        &release,
        &game,
        Of::Event(&event_id),
    )
    .await?;
    let view = EventView {
        release: release.clone(),
        event,
        lists,
    };
    Ok(moderated(&release, &request, reader.as_ref(), view))
}

/// A list of an event, with its lines.
#[utoipa::path(get, path = "/games/{game}/lists/{list_id}", tag = "metagame",
    params(("game" = String, Path, description = "The game."), ("list_id" = String, Path, description = "The list.")),
    responses((status = 200, body = ListView)))]
async fn read_list(
    State(area): State<Metagame>,
    reader: Option<Actor>,
    request: HeaderMap,
    InPath((game, list_id)): InPath<(String, String)>,
) -> Result<Response> {
    let release = area.served().await?;
    let mut list = sqlx::query_as!(
        Placed,
        "SELECT l.list_id, l.event_id, l.kind, l.player_id, NULL::text AS \"handle?\", NULL::text AS \"profile?\", a.archetype AS \"archetype?\", l.rank, l.wins, l.losses, l.draws \
         FROM lists l LEFT JOIN archetypes a ON a.release = l.release AND a.list_id = l.list_id \
         WHERE l.release = $1 AND l.game_id = $2 AND l.list_id = $3",
        release,
        game,
        list_id
    )
    .fetch_optional(area.inner.db.pool())
    .await?
    .ok_or_else(Problem::not_found)?;
    area.name(reader.as_ref(), std::slice::from_mut(&mut list))
        .await?;
    let entries = sqlx::query_as!(
        Line,
        "SELECT section, line, name, qty, item_id FROM entries WHERE release = $1 AND list_id = $2 \
         ORDER BY section, line",
        release,
        list_id
    )
    .fetch_all(area.inner.db.pool())
    .await?;
    let view = ListView {
        release: release.clone(),
        list,
        entries,
    };
    Ok(moderated(&release, &request, reader.as_ref(), view))
}

/// A player's lists across the release's events, under their pseudonym.
#[utoipa::path(get, path = "/games/{game}/players/{player_id}", tag = "metagame",
    params(("game" = String, Path, description = "The game."), ("player_id" = String, Path, description = "The player's pseudonym.")),
    responses((status = 200, body = PlayerView)))]
async fn read_player(
    State(area): State<Metagame>,
    reader: Option<Actor>,
    request: HeaderMap,
    InPath((game, player_id)): InPath<(String, String)>,
) -> Result<Response> {
    let release = area.served().await?;
    let lists = placed(
        &area,
        reader.as_ref(),
        &release,
        &game,
        Of::Player(&player_id),
    )
    .await?;
    if lists.is_empty() {
        return Err(Problem::not_found());
    }
    let (handle, profile) = (lists[0].handle.clone(), lists[0].profile.clone());
    let view = PlayerView {
        release: release.clone(),
        player_id,
        handle,
        profile,
        lists,
    };
    Ok(moderated(&release, &request, reader.as_ref(), view))
}
