//! The metagame area: the events of the data release, the lists played at them, and their
//! lines, read-only, and the pages of a player known by the release's pseudonym.
//!
//! The release names no player: `player_id` is a keyed pseudonym the platform made, so a
//! player's page gathers their results without saying who they are. Every answer names the
//! release it was read from, as the catalog's do.

#![forbid(unsafe_code)]

use std::sync::Arc;

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use object_store::ObjectStore;
use riffle_service_catalog::released;
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{InPath, InQuery};
use riffle_service_kernel::{Database, Problem, Result, db};
use riffle_service_limits::Limiter;
use riffle_service_releases::{self as releases, Dataset, Loaded, Table};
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
    area: AREA,
    tables: &[
        Table::plain("events"),
        Table::plain("lists"),
        Table::plain("entries"),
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
}

// A day as `YYYY-MM-DD`.
time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// An event of the release.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Event {
    pub event_id: String,
    pub name: String,
    pub format: String,
    pub kind: String,
    #[serde(with = "day")]
    #[schema(value_type = String, format = Date)]
    pub date: Date,
    pub players: Option<i32>,
    /// Where the event's results were published.
    pub url: String,
    pub source: String,
}

/// An event with the lists played at it, best placed first.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = MetagameEvent)]
pub struct EventView {
    pub release: String,
    pub event: Event,
    pub lists: Vec<Placed>,
}

/// A list as it placed at an event.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Placed {
    pub list_id: String,
    pub event_id: String,
    pub kind: String,
    /// The player's pseudonym, the same for one player across events.
    pub player_id: Option<String>,
    pub rank: Option<i32>,
    pub wins: Option<i32>,
    pub losses: Option<i32>,
    pub draws: Option<i32>,
}

/// One line of a list.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Line {
    pub section: String,
    pub line: i32,
    pub name: String,
    pub qty: i32,
    pub item_id: Option<String>,
}

/// A list of an event, with its lines.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ListView {
    pub release: String,
    pub list: Placed,
    pub entries: Vec<Line>,
}

/// A player's results, newest event first, under their pseudonym.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = MetagamePlayer)]
pub struct PlayerView {
    pub release: String,
    pub player_id: String,
    pub lists: Vec<Placed>,
}

impl Metagame {
    /// The area over a database.
    pub fn new(database: &DatabaseSettings) -> std::result::Result<Self, String> {
        let connect = |role: &str| {
            Database::connect(database, role).map_err(|error| format!("{role}: {error}"))
        };
        Ok(Self {
            inner: Arc::new(Inner {
                db: connect(&db::runtime_role(AREA))?,
                load: connect(db::RELEASE_LOAD)?,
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

    /// Load a version of the metagame dataset from a store of releases and serve it. With no
    /// version named, the latest is loaded.
    pub async fn load(&self, store: &dyn ObjectStore, version: Option<&str>) -> Result<Loaded> {
        releases::load(&self.inner.load, &METAGAME, store, version).await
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
/// placed first.
async fn placed(area: &Metagame, release: &str, game: &str, of: Of<'_>) -> Result<Vec<Placed>> {
    let (event, player) = match of {
        Of::Event(event) => (Some(event), None),
        Of::Player(player) => (None, Some(player)),
    };
    Ok(sqlx::query_as!(
        Placed,
        "SELECT l.list_id, l.event_id, l.kind, l.player_id, l.rank, l.wins, l.losses, l.draws \
         FROM lists l JOIN events e ON e.release = l.release AND e.event_id = l.event_id \
         WHERE l.release = $1 AND l.game_id = $2 AND ($3::text IS NULL OR l.event_id = $3) \
           AND ($4::text IS NULL OR l.player_id = $4) \
         ORDER BY e.date DESC, l.event_id, l.rank NULLS LAST, l.list_id",
        release,
        game,
        event,
        player
    )
    .fetch_all(area.inner.db.pool())
    .await?)
}

/// An event with the lists played at it.
#[utoipa::path(get, path = "/games/{game}/events/{event_id}", tag = "metagame",
    params(("game" = String, Path, description = "The game."), ("event_id" = String, Path, description = "The event.")),
    responses((status = 200, body = EventView)))]
async fn read_event(
    State(area): State<Metagame>,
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
    let lists = placed(&area, &release, &game, Of::Event(&event_id)).await?;
    let view = EventView {
        release: release.clone(),
        event,
        lists,
    };
    Ok(released(&release, &request, view))
}

/// A list of an event, with its lines.
#[utoipa::path(get, path = "/games/{game}/lists/{list_id}", tag = "metagame",
    params(("game" = String, Path, description = "The game."), ("list_id" = String, Path, description = "The list.")),
    responses((status = 200, body = ListView)))]
async fn read_list(
    State(area): State<Metagame>,
    request: HeaderMap,
    InPath((game, list_id)): InPath<(String, String)>,
) -> Result<Response> {
    let release = area.served().await?;
    let list = sqlx::query_as!(
        Placed,
        "SELECT list_id, event_id, kind, player_id, rank, wins, losses, draws FROM lists \
         WHERE release = $1 AND game_id = $2 AND list_id = $3",
        release,
        game,
        list_id
    )
    .fetch_optional(area.inner.db.pool())
    .await?
    .ok_or_else(Problem::not_found)?;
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
    Ok(released(&release, &request, view))
}

/// A player's lists across the release's events, under their pseudonym.
#[utoipa::path(get, path = "/games/{game}/players/{player_id}", tag = "metagame",
    params(("game" = String, Path, description = "The game."), ("player_id" = String, Path, description = "The player's pseudonym.")),
    responses((status = 200, body = PlayerView)))]
async fn read_player(
    State(area): State<Metagame>,
    request: HeaderMap,
    InPath((game, player_id)): InPath<(String, String)>,
) -> Result<Response> {
    let release = area.served().await?;
    let lists = placed(&area, &release, &game, Of::Player(&player_id)).await?;
    if lists.is_empty() {
        return Err(Problem::not_found());
    }
    let view = PlayerView {
        release: release.clone(),
        player_id,
        lists,
    };
    Ok(released(&release, &request, view))
}
