//! The catalog area: a read-only copy of the current data release, its catalog and its
//! search tables.
//!
//! Every answer names the release it was read from, in `X-Riffle-Release` and as its entity
//! tag, so a client and the edge's cache keep an answer for exactly as long as the release
//! is served. The area depends on no other; what the others need of it is a method of
//! [`Catalog`].

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use object_store::ObjectStore;
use riffle_core_api::{Row, TableRow, Value as CoreValue};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{InPath, InQuery, text};
use riffle_service_kernel::{Database, Problem, Result, db};
use riffle_service_limits::Limiter;
use riffle_service_releases::{self as releases, Dataset, Table};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::migrate::Migrator;
use time::{Date, OffsetDateTime};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

pub use riffle_service_releases::{CHANNEL, Loaded};

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "catalog";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// The catalog dataset of the releases, and the tables it is loaded into.
pub const CATALOG: Dataset = Dataset {
    name: "catalog",
    area: AREA,
    tables: &[
        Table::plain("games"),
        Table::plain("sets"),
        Table::plain("items"),
        Table::plain("products"),
        Table::plain("printings"),
        Table::plain("rulings"),
        Table::plain("legalities"),
    ],
};

/// The search dataset: what the search language reads, a row per item and per printing.
pub const SEARCH: Dataset = Dataset {
    name: "search",
    area: AREA,
    tables: &[
        Table {
            name: "search_items",
            whole: true,
        },
        Table {
            name: "search_printings",
            whole: true,
        },
        Table::plain("search_names"),
    ],
};

/// The header every answer names its release in.
pub const RELEASE_HEADER: &str = "x-riffle-release";

/// The catalog area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Catalog {
    inner: Arc<Inner>,
}

/// One game's search rows in one release.
type SearchRows = Arc<Searchable>;

struct Inner {
    db: Database,
    load: Database,
    /// The rows search runs over, by release and game, read once per release.
    rows: RwLock<HashMap<(String, String), SearchRows>>,
}

/// One thing a game has: a card, a unit, a paint.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Item {
    pub item_id: String,
    pub component: String,
    pub name: String,
    pub collectible: bool,
    /// The item this one was folded into, when two turned out to be one.
    pub merged_into: Option<String>,
}

impl Catalog {
    /// The area over a database.
    pub fn new(database: &DatabaseSettings) -> std::result::Result<Self, String> {
        let connect = |role: &str| {
            Database::connect(database, role).map_err(|error| format!("{role}: {error}"))
        };
        Ok(Self {
            inner: Arc::new(Inner {
                db: connect(&db::runtime_role(AREA))?,
                load: connect(db::RELEASE_LOAD)?,
                rows: RwLock::default(),
            }),
        })
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// The area's routes, to be served under `/v1/catalog`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(read_release))
            .routes(routes!(list_games))
            .routes(routes!(list_sets))
            .routes(routes!(read_item))
            .routes(routes!(list_printings))
            .with_state(self.clone())
    }

    /// The catalog release being served, or nothing before the first load.
    pub async fn current(&self) -> Result<Option<String>> {
        releases::current(self.inner.db.pool(), CATALOG.name).await
    }

    /// The release of a dataset the catalog serves, or a refusal saying none is loaded yet.
    pub async fn served(&self, dataset: &Dataset) -> Result<String> {
        releases::served(self.inner.db.pool(), dataset).await
    }

    /// Load a version of the catalog and search datasets from a store of releases and serve
    /// them. With no version named, each dataset's latest is loaded.
    pub async fn load(
        &self,
        store: &dyn ObjectStore,
        version: Option<&str>,
    ) -> Result<Vec<Loaded>> {
        let mut loaded = Vec::new();
        for dataset in [&CATALOG, &SEARCH] {
            loaded.push(releases::load(&self.inner.load, dataset, store, version).await?);
        }
        self.inner
            .rows
            .write()
            .expect("no reader panics while holding the cache")
            .clear();
        Ok(loaded)
    }

    /// One item of the release being served.
    pub async fn item(&self, game: &str, item_id: &str) -> Result<Option<Item>> {
        let release = self.served(&CATALOG).await?;
        Ok(sqlx::query_as!(
            Item,
            "SELECT item_id, component, name, collectible, merged_into FROM items \
             WHERE release = $1 AND game_id = $2 AND item_id = $3",
            release,
            game,
            item_id
        )
        .fetch_optional(self.inner.db.pool())
        .await?)
    }

    /// What a search of one game reads, with the search release it is from: a row for each
    /// printing, joined from the search dataset's tables by the core as every host joins
    /// them. It is read from the database once per release and kept.
    pub async fn search_rows(&self, game: &str) -> Result<(String, Arc<Searchable>)> {
        let release = self.served(&SEARCH).await?;
        let key = (release.clone(), game.to_owned());
        let kept = self
            .inner
            .rows
            .read()
            .expect("no writer panics while holding the cache")
            .get(&key)
            .cloned();
        if let Some(rows) = kept {
            return Ok((release, rows));
        }
        let pool = self.inner.db.pool();
        let items = sqlx::query!(
            "SELECT item_id, name, fields FROM search_items WHERE release = $1 AND game_id = $2",
            release,
            game
        )
        .fetch_all(pool)
        .await?;
        let names = sqlx::query!(
            "SELECT item_id, name FROM search_names WHERE release = $1 AND game_id = $2 ORDER BY item_id, lang, name",
            release,
            game
        )
        .fetch_all(pool)
        .await?;
        let printings = sqlx::query!(
            "SELECT product_id, item_id, fields FROM search_printings WHERE release = $1 AND game_id = $2 \
             ORDER BY product_id",
            release,
            game
        )
        .fetch_all(pool)
        .await?;

        let table_row = |fields: Value, own: [(&str, String); 3]| {
            let mut columns: HashMap<String, CoreValue> = match fields {
                Value::Object(fields) => fields
                    .into_iter()
                    .filter_map(|(name, value)| Some((name, serde_json::from_value(value).ok()?)))
                    .collect(),
                _ => HashMap::new(),
            };
            for (name, value) in own {
                columns.insert(name.to_owned(), CoreValue::Text(value));
            }
            TableRow { columns }
        };
        let game_id = || ("game_id", game.to_owned());
        let item_names: HashMap<String, String> = items
            .iter()
            .map(|item| (item.item_id.clone(), item.name.clone()))
            .collect();
        let items: Vec<TableRow> = items
            .into_iter()
            .map(|item| {
                table_row(
                    item.fields,
                    [("item_id", item.item_id), ("name", item.name), game_id()],
                )
            })
            .collect();
        let names: Vec<TableRow> = names
            .into_iter()
            .map(|name| {
                table_row(
                    Value::Null,
                    [("item_id", name.item_id), ("name", name.name), game_id()],
                )
            })
            .collect();
        let printings: Vec<TableRow> = printings
            .into_iter()
            .map(|printing| {
                table_row(
                    printing.fields,
                    [
                        ("item_id", printing.item_id),
                        ("product_id", printing.product_id),
                        game_id(),
                    ],
                )
            })
            .collect();
        let dataset = riffle_core_query::search_dataset(
            game,
            Some(release.clone()),
            &items,
            &printings,
            &names,
        );
        let searchable = Searchable {
            item_of: dataset
                .products
                .into_iter()
                .map(|product| (product.product_id, product.item_id))
                .collect(),
            rows: dataset.rows,
            item_names,
        };
        let rows = Arc::new(searchable);
        let mut cache = self
            .inner
            .rows
            .write()
            .expect("no reader panics while holding the cache");
        cache.retain(|(kept_release, _), _| *kept_release == release);
        cache.insert(key, rows.clone());
        Ok((release, rows))
    }

    /// The items of one game whose name, in any language, is the given name as the core
    /// folds names.
    pub async fn items_named(&self, game: &str, folded: &str) -> Result<Vec<String>> {
        let release = self.served(&SEARCH).await?;
        Ok(sqlx::query_scalar!(
            "SELECT DISTINCT item_id FROM search_names WHERE release = $1 AND game_id = $2 AND folded = $3 \
             ORDER BY item_id",
            release,
            game,
            folded
        )
        .fetch_all(self.inner.db.pool())
        .await?)
    }
}

/// What a search of one game reads in one release.
#[derive(Debug, Default)]
pub struct Searchable {
    /// A row for each printing, by its product id, with its fields and its item's.
    pub rows: Vec<Row>,
    /// The item each printing is a printing of.
    pub item_of: HashMap<String, String>,
    /// Each item's own name.
    pub item_names: HashMap<String, String>,
}

/// An answer read from a release: it carries the release's name, may be kept by any cache
/// until the release changes, and is not sent again to a client that already has it.
pub fn released(release: &str, request: &HeaderMap, body: impl Serialize) -> Response {
    let tag = format!("\"{release}\"");
    let mut headers = HeaderMap::new();
    for (name, value) in [
        (header::ETAG.as_str(), tag.as_str()),
        (RELEASE_HEADER, release),
    ] {
        if let (Ok(name), Ok(value)) = (
            header::HeaderName::try_from(name),
            HeaderValue::from_str(value),
        ) {
            headers.insert(name, value);
        }
    }
    headers.insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("public, max-age=300"),
    );
    if text(request, header::IF_NONE_MATCH.as_str()) == Some(tag.as_str()) {
        (StatusCode::NOT_MODIFIED, headers).into_response()
    } else {
        (headers, Json(body)).into_response()
    }
}

// A day as `YYYY-MM-DD`, as the description of the routes says.
time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// The release being served and the terms its data is shown under.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ReleaseView {
    pub release: String,
    #[serde(with = "time::serde::rfc3339::option")]
    pub created: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339")]
    pub loaded_at: OffsetDateTime,
    /// The licence of the release, as its manifest states it.
    #[schema(value_type = Object)]
    pub license: Value,
    /// The notice each source asks for.
    #[schema(value_type = Object)]
    pub attributions: Value,
    /// What the publish step allowed for each source's data.
    #[schema(value_type = Object)]
    pub permissions: Value,
}

#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Game {
    pub game_id: String,
    pub name: String,
    pub components: Vec<String>,
    pub markets: Vec<String>,
    pub finishes: Vec<String>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Set {
    pub set_id: String,
    pub code: String,
    pub name: String,
    pub set_type: Option<String>,
    #[serde(with = "day::option")]
    pub released_at: Option<Date>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Printing {
    pub product_id: String,
    pub item_id: String,
    pub set_id: Option<String>,
    pub collector_number: String,
    pub lang: String,
    pub rarity: Option<String>,
    pub finishes: Vec<String>,
    pub illustration_id: Option<String>,
    pub image_url: Option<String>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Ruling {
    #[serde(with = "day")]
    pub published_at: Date,
    pub source: String,
    pub text: String,
}

#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Legality {
    pub format: String,
    pub market: String,
    pub status: String,
}

/// An item with everything the release says of it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ItemView {
    #[serde(flatten)]
    pub item: Item,
    pub printings: Vec<Printing>,
    pub rulings: Vec<Ruling>,
    pub legalities: Vec<Legality>,
}

/// The release being served.
#[utoipa::path(get, path = "/release", tag = "catalog", responses((status = 200, body = ReleaseView)))]
async fn read_release(State(catalog): State<Catalog>, headers: HeaderMap) -> Result<Response> {
    let release = catalog.served(&CATALOG).await?;
    let view = sqlx::query_as!(
        ReleaseView,
        r#"SELECT release, created, loaded_at,
                  coalesce(manifest->'license', '{}') AS "license!",
                  coalesce(manifest->'attributions', '{}') AS "attributions!",
                  coalesce(manifest->'permissions', '{}') AS "permissions!"
           FROM releases WHERE dataset = $1 AND release = $2"#,
        CATALOG.name,
        release
    )
    .fetch_one(catalog.inner.db.pool())
    .await?;
    Ok(released(&release, &headers, view))
}

/// The games the release covers.
#[utoipa::path(get, path = "/games", tag = "catalog", responses((status = 200, body = [Game])))]
async fn list_games(State(catalog): State<Catalog>, headers: HeaderMap) -> Result<Response> {
    let release = catalog.served(&CATALOG).await?;
    let games = sqlx::query_as!(
        Game,
        "SELECT game_id, name, components, markets, finishes FROM games WHERE release = $1 ORDER BY game_id",
        release
    )
    .fetch_all(catalog.inner.db.pool())
    .await?;
    Ok(released(&release, &headers, games))
}

/// A game's sets, newest first.
#[utoipa::path(
    get,
    path = "/games/{game}/sets",
    tag = "catalog",
    params(("game" = String, Path, description = "The game's id, such as `mtg`.")),
    responses((status = 200, body = [Set]))
)]
async fn list_sets(
    State(catalog): State<Catalog>,
    headers: HeaderMap,
    InPath(game): InPath<String>,
) -> Result<Response> {
    let release = catalog.served(&CATALOG).await?;
    let sets = sqlx::query_as!(
        Set,
        "SELECT set_id, code, name, set_type, released_at FROM sets WHERE release = $1 AND game_id = $2 \
         ORDER BY released_at DESC NULLS LAST, set_id",
        release,
        game
    )
    .fetch_all(catalog.inner.db.pool())
    .await?;
    Ok(released(&release, &headers, sets))
}

/// One item, with its printings, rulings, and legality in each format.
#[utoipa::path(
    get,
    path = "/games/{game}/items/{item_id}",
    tag = "catalog",
    params(
        ("game" = String, Path, description = "The game's id."),
        ("item_id" = String, Path, description = "The item's id.")
    ),
    responses((status = 200, body = ItemView))
)]
async fn read_item(
    State(catalog): State<Catalog>,
    headers: HeaderMap,
    InPath((game, item_id)): InPath<(String, String)>,
) -> Result<Response> {
    let release = catalog.served(&CATALOG).await?;
    let item = catalog
        .item(&game, &item_id)
        .await?
        .ok_or_else(Problem::not_found)?;
    let pool = catalog.inner.db.pool();
    let printings = sqlx::query_as!(
        Printing,
        "SELECT p.product_id, p.item_id, d.set_id, p.collector_number, p.lang, p.rarity, p.finishes, \
                p.illustration_id, p.image_url \
         FROM printings p LEFT JOIN products d USING (release, game_id, product_id) \
         WHERE p.release = $1 AND p.game_id = $2 AND p.item_id = $3 ORDER BY p.product_id",
        release,
        game,
        item_id
    )
    .fetch_all(pool)
    .await?;
    let rulings = sqlx::query_as!(
        Ruling,
        "SELECT published_at, source, text FROM rulings WHERE release = $1 AND game_id = $2 AND item_id = $3 \
         ORDER BY published_at, source",
        release,
        game,
        item_id
    )
    .fetch_all(pool)
    .await?;
    let legalities = sqlx::query_as!(
        Legality,
        "SELECT format, market, status FROM legalities WHERE release = $1 AND game_id = $2 AND item_id = $3 \
         ORDER BY format, market",
        release,
        game,
        item_id
    )
    .fetch_all(pool)
    .await?;
    Ok(released(
        &release,
        &headers,
        ItemView {
            item,
            printings,
            rulings,
            legalities,
        },
    ))
}

/// A set's printings, in collector order, a page at a time.
#[utoipa::path(
    get,
    path = "/games/{game}/sets/{set_id}/printings",
    tag = "catalog",
    params(
        ("game" = String, Path, description = "The game's id."),
        ("set_id" = String, Path, description = "The set's id."),
        PageRequest
    ),
    responses((status = 200, body = Page<Printing>))
)]
async fn list_printings(
    State(catalog): State<Catalog>,
    headers: HeaderMap,
    InPath((game, set_id)): InPath<(String, String)>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Response> {
    let release = catalog.served(&CATALOG).await?;
    let after = page.after::<(String, String)>()?.unwrap_or_default();
    let printings = sqlx::query_as!(
        Printing,
        "SELECT p.product_id, p.item_id, d.set_id, p.collector_number, p.lang, p.rarity, p.finishes, \
                p.illustration_id, p.image_url \
         FROM printings p JOIN products d USING (release, game_id, product_id) \
         WHERE p.release = $1 AND p.game_id = $2 AND d.set_id = $3 \
           AND (p.collector_number, p.product_id) > ($4, $5) \
         ORDER BY p.collector_number, p.product_id LIMIT $6",
        release,
        game,
        set_id,
        after.0,
        after.1,
        page.size() + 1
    )
    .fetch_all(catalog.inner.db.pool())
    .await?;
    let page = Page::new(printings, page.size(), |printing| {
        (
            printing.collector_number.clone(),
            printing.product_id.clone(),
        )
    });
    Ok(released(&release, &headers, page))
}
