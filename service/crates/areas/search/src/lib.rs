//! The search area: the core's search language over the catalog, and an index of what people
//! have made public.
//!
//! A catalog search is evaluated in memory by the same parser and evaluator every client
//! uses, over the rows the catalog area keeps for the release being served, so the service
//! and a client give one answer to one expression. The public index is fed by other areas'
//! events and never reads their tables.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;
use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use riffle_core_api::QueryError;
use riffle_service_catalog::Catalog;
use riffle_service_kernel::db::{self, Database, Settings as DatabaseSettings};
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{InPath, InQuery};
use riffle_service_kernel::{Problem, Result, UserData, UserId};
use riffle_service_limits::Limiter;
use riffle_service_outbox::{Consumer, Event};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

/// The area's name, which is also its schema's.
pub const AREA: &str = "search";

/// The area's migrations.
pub static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// The longest search text read, in characters. Longer text is refused before it is parsed.
pub const QUERY_LENGTH_MOST: usize = 500;

/// The kind a profile has in the public index.
const PROFILE: &str = "social.profile";

#[derive(Clone)]
pub struct Search {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    catalog: Catalog,
}

impl Search {
    /// The area over a database, reading the catalog through its interface.
    pub fn new(database: &DatabaseSettings, catalog: Catalog) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner { db, catalog }),
        })
    }

    /// The area's routes, to be served under `/v1/search`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(search_items))
            .routes(routes!(search_public))
            .with_state(self.clone())
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    async fn index(&self, kind: &str, id: Uuid, entry: Option<(&str, &str)>) -> Result<()> {
        let pool = self.inner.db.pool();
        match entry {
            Some((title, body)) => {
                sqlx::query!(
                    "INSERT INTO public_index (kind, id, user_id, title, body) VALUES ($1, $2, $2, $3, $4) \
                     ON CONFLICT (kind, id) DO UPDATE SET title = EXCLUDED.title, body = EXCLUDED.body",
                    kind,
                    id,
                    title,
                    body
                )
                .execute(pool)
                .await?
            }
            None => sqlx::query!("DELETE FROM public_index WHERE kind = $1 AND id = $2", kind, id).execute(pool).await?,
        };
        Ok(())
    }
}

fn text_of<'a>(payload: &'a Value, field: &str) -> &'a str {
    payload[field].as_str().unwrap_or_default()
}

/// Keeps the public index in step with what other areas say is public. Seeing an event a
/// second time writes the same row again, or deletes one already gone.
#[async_trait]
impl Consumer for Search {
    fn name(&self) -> &'static str {
        "search.public_index"
    }

    async fn consume(&self, event: &Event) -> Result<()> {
        if let (true, Some(user)) = (event.is("social", "social.profile_changed"), event.user_id) {
            let payload = &event.payload;
            let title = format!(
                "{} {}",
                text_of(payload, "handle"),
                text_of(payload, "display_name")
            );
            let shown = payload["visible"].as_bool().unwrap_or(false);
            self.index(
                PROFILE,
                user,
                shown.then_some((title.as_str(), text_of(payload, "bio"))),
            )
            .await?;
        }
        Ok(())
    }
}

#[async_trait]
impl UserData for Search {
    fn area(&self) -> &'static str {
        AREA
    }

    /// The index holds only copies of what other areas export, so it adds nothing.
    async fn export(&self, _user: UserId) -> Result<Value> {
        Ok(Value::Null)
    }

    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        db::delete_owned(erasure, &["public_index"], user).await?;
        Ok(())
    }
}

/// What to search for.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct Asked {
    /// The search text.
    pub q: String,
}

impl Asked {
    fn text(&self) -> Result<&str> {
        let text = self.q.trim();
        if text.is_empty() || text.chars().count() > QUERY_LENGTH_MOST {
            return Err(Problem::invalid(
                "search.query_invalid",
                "The search text cannot be read.",
            )
            .with("length_most", QUERY_LENGTH_MOST as u64));
        }
        Ok(text)
    }
}

/// One item a search matched.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Hit {
    pub item_id: String,
    pub name: String,
}

/// A page of the items a search matched, in the order of their ids.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Hits {
    /// The release whose data the search read.
    pub release: String,
    /// How many items matched in all.
    pub total: usize,
    #[serde(flatten)]
    pub page: Page<Hit>,
}

/// Search a game's items with the search language, such as `t:creature c:rg cost<=3`.
#[utoipa::path(
    get,
    path = "/{game}/items",
    tag = "search",
    params(("game" = String, Path, description = "The game's code, such as `mtg`."), Asked, PageRequest),
    responses((status = 200, body = Hits))
)]
async fn search_items(
    State(area): State<Search>,
    InPath(game): InPath<String>,
    InQuery(asked): InQuery<Asked>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Hits>> {
    let text = asked.text()?;
    let after: Option<String> = page.after()?;
    // The text is checked before the rows are fetched, so a mistake costs no read.
    refuse(riffle_core_query::check(&game, text))?;
    let (release, searchable) = area.inner.catalog.search_rows(&game).await?;
    let matches = riffle_core_query::matching(&game, text, &searchable.rows, Some(release.clone()));
    refuse(matches.errors)?;
    // The rows are printings; a hit is an item, once, however many of its printings matched.
    let items: BTreeSet<&String> = matches
        .ids
        .iter()
        .filter_map(|product| searchable.item_of.get(product))
        .collect();
    let total = items.len();
    if let Some(after) = &after
        && !items.contains(after)
    {
        return Err(stale());
    }
    let hits: Vec<Hit> = items
        .into_iter()
        .filter(|item| after.as_ref().is_none_or(|after| *item > after))
        .take(page.size() as usize + 1)
        .map(|item| Hit {
            item_id: item.clone(),
            name: searchable.item_names.get(item).cloned().unwrap_or_default(),
        })
        .collect();
    let page = Page::new(hits, page.size(), |hit| hit.item_id.clone());
    Ok(Json(Hits {
        release,
        total,
        page,
    }))
}

/// The refusal for a page token from an earlier release that no longer holds its item.
fn stale() -> Problem {
    Problem::invalid(
        "request.page_token_invalid",
        "The page token is not one this list gave.",
    )
}

fn refuse(errors: Vec<QueryError>) -> Result<()> {
    if errors.is_empty() {
        Ok(())
    } else {
        Err(
            Problem::invalid("search.query_invalid", "The search text cannot be read.")
                .with_errors(&errors),
        )
    }
}

/// One public thing a search matched.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PublicHit {
    /// The kind of thing, such as `social.profile`.
    pub kind: String,
    pub id: Uuid,
    pub user_id: UserId,
    pub title: String,
}

/// Search what people have made public, by whole words.
#[utoipa::path(
    get,
    path = "/public",
    tag = "search",
    params(Asked, PageRequest),
    responses((status = 200, body = Page<PublicHit>))
)]
async fn search_public(
    State(area): State<Search>,
    InQuery(asked): InQuery<Asked>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<PublicHit>>> {
    let text = asked.text()?;
    let after: Option<(String, Uuid)> = page.after()?;
    let (after_kind, after_id) = after.unzip();
    let hits = sqlx::query_as!(
        PublicHit,
        "SELECT kind, id, user_id, title FROM public_index \
         WHERE words @@ plainto_tsquery('simple', $1) AND ($2::text IS NULL OR (kind, id) > ($2, $3)) \
         ORDER BY kind, id LIMIT $4",
        text,
        after_kind,
        after_id,
        page.size() + 1
    )
    .fetch_all(area.inner.db.pool())
    .await?;
    Ok(Json(Page::new(hits, page.size(), |hit| {
        (hit.kind.clone(), hit.id)
    })))
}
