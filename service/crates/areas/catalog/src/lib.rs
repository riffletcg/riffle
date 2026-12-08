//! The catalog area: a read-only copy of the current data release, its catalog and its
//! search tables.
//!
//! Every answer names the release it was read from, in `X-Riffle-Release` and as its entity
//! tag, so a client and the edge's cache keep an answer for exactly as long as the release
//! is served. The area depends on no other; what the others need of it is a method of
//! [`Catalog`].

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use riffle_core_api::{TableRow, Value as CoreValue};
use riffle_core_query::FoldedRow;
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{InPath, InQuery};
use riffle_service_kernel::{Database, Problem, Result, db};
use riffle_service_limits::Limiter;
use riffle_service_releases::{self as releases, Bucket, Dataset, LATEST, Table};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::migrate::Migrator;
use time::{Date, OffsetDateTime};
use tokio::sync::OnceCell;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

pub use riffle_service_releases::{Loaded, RELEASE_HEADER, moderated, not_modified, released};

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "catalog";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// The catalog dataset of the releases, and the tables it is loaded into.
pub const CATALOG: Dataset = Dataset {
    name: "catalog",
    channel: LATEST,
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
/// Their fields are kept whole for the core to read, so a release with a field the core
/// cannot read is refused when it is loaded, not found when it is searched.
pub const SEARCH: Dataset = Dataset {
    name: "search",
    channel: LATEST,
    area: AREA,
    tables: &[
        Table::whole("search_items", readable),
        Table::whole("search_printings", readable),
        Table::plain("search_names"),
    ],
};

/// The catalog area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Catalog {
    inner: Arc<Inner>,
}

/// One game's search rows in one release, read once by whichever search asks first while
/// the others wait for it.
type SearchRows = Arc<OnceCell<Arc<Searchable>>>;

struct Inner {
    db: Database,
    load: Database,
    /// The rows search runs over, by release and game, kept for the release being served.
    rows: Mutex<HashMap<(String, String), SearchRows>>,
}

/// One thing a game has: a card, a unit, a paint.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Item {
    /// The item's id, the same in every release.
    pub item_id: String,
    /// What kind of thing it is in its game, such as `card`.
    pub component: String,
    /// Its name in English, or in its game's own language.
    pub name: String,
    /// Whether one can own a copy, which a token or a rules card is not.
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
                rows: Mutex::default(),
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
        releases::current(self.inner.db.pool(), &CATALOG).await
    }

    /// The release of a dataset the catalog serves, or a refusal saying none is loaded yet.
    pub async fn served(&self, dataset: &Dataset) -> Result<String> {
        releases::served(self.inner.db.pool(), dataset).await
    }

    /// Load a version of the catalog and search datasets from a bucket of releases and serve
    /// them. With no version named, each dataset's latest is loaded.
    pub async fn load(&self, bucket: &Bucket, version: Option<&str>) -> Result<Vec<Loaded>> {
        let mut loaded = Vec::new();
        for dataset in [&CATALOG, &SEARCH] {
            loaded.push(releases::load(&self.inner.load, dataset, bucket, version).await?);
        }
        self.inner
            .rows
            .lock()
            .expect("nothing panics while holding the cache")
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
        let kept = {
            let mut cache = self
                .inner
                .rows
                .lock()
                .expect("nothing panics while holding the cache");
            cache.retain(|(kept_release, _), _| *kept_release == release);
            cache
                .entry((release.clone(), game.to_owned()))
                .or_default()
                .clone()
        };
        let rows = kept
            .get_or_try_init(|| self.read_searchable(&release, game))
            .await?
            .clone();
        Ok((release, rows))
    }

    /// Read one game's search rows of a release, then join them and fold their text, off the
    /// runtime's threads, since both take a while for a large game.
    async fn read_searchable(&self, release: &str, game: &str) -> Result<Arc<Searchable>> {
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
        let items: Vec<(String, String, Value)> = items
            .into_iter()
            .map(|item| (item.item_id, item.name, item.fields))
            .collect();
        let names: Vec<(String, String)> = names
            .into_iter()
            .map(|name| (name.item_id, name.name))
            .collect();
        let printings: Vec<(String, String, Value)> = printings
            .into_iter()
            .map(|printing| (printing.product_id, printing.item_id, printing.fields))
            .collect();
        let (release, game) = (release.to_owned(), game.to_owned());
        let joined = tokio::task::spawn_blocking(move || {
            Searchable::join(&game, release, items, names, printings)
        })
        .await
        .map_err(Problem::internal)??;
        Ok(Arc::new(joined))
    }

    /// A game's sets, newest first, with the release they are from.
    pub async fn sets(&self, game: &str) -> Result<(String, Vec<Set>)> {
        let release = self.served(&CATALOG).await?;
        let sets = sqlx::query_as!(
            Set,
            "SELECT set_id, code, name, set_type, released_at, card_count FROM sets WHERE release = $1 AND game_id = $2 \
             ORDER BY released_at DESC NULLS LAST, set_id",
            release,
            game
        )
        .fetch_all(self.inner.db.pool())
        .await?;
        Ok((release, sets))
    }

    /// The picture of each of these printings of a game that has one, by its product.
    pub async fn pictures(
        &self,
        game: &str,
        products: &[String],
    ) -> Result<HashMap<String, String>> {
        let release = self.served(&CATALOG).await?;
        let pictures = sqlx::query!(
            "SELECT product_id, image_url AS \"image_url!\" FROM printings \
             WHERE release = $1 AND game_id = $2 AND product_id = ANY($3) AND image_url IS NOT NULL",
            release,
            game,
            products
        )
        .fetch_all(self.inner.db.pool())
        .await?;
        Ok(pictures
            .into_iter()
            .map(|picture| (picture.product_id, picture.image_url))
            .collect())
    }

    /// The items of one game whose name, in any language, is the given name as the core
    /// folds names.
    pub async fn items_named(&self, game: &str, folded: &str) -> Result<Vec<String>> {
        let mut named = self.items_named_each(game, &[folded.to_owned()]).await?;
        Ok(named.remove(folded).unwrap_or_default())
    }

    /// The items of one game that each of several names is, in any language, as the core
    /// folds names, read at once: by each folded name, the ids of the items it names, in
    /// order. A name that names no item is left out.
    pub async fn items_named_each(
        &self,
        game: &str,
        folded: &[String],
    ) -> Result<HashMap<String, Vec<String>>> {
        let release = self.served(&SEARCH).await?;
        let rows = sqlx::query!(
            "SELECT DISTINCT folded, item_id FROM search_names \
             WHERE release = $1 AND game_id = $2 AND folded = ANY($3) ORDER BY folded, item_id",
            release,
            game,
            folded
        )
        .fetch_all(self.inner.db.pool())
        .await?;
        let mut named: HashMap<String, Vec<String>> = HashMap::new();
        for row in rows {
            named.entry(row.folded).or_default().push(row.item_id);
        }
        Ok(named)
    }
}

/// What a search of one game reads in one release.
#[derive(Debug, Default)]
pub struct Searchable {
    /// A row for each printing, by its product id, with its fields and its item's, its text
    /// folded once so that no search folds it again.
    pub rows: Vec<FoldedRow>,
    /// The item each printing is a printing of.
    pub item_of: HashMap<String, String>,
    /// Each item's own name, as it is shown and as the core folds it.
    pub names: HashMap<String, ItemName>,
}

/// An item's own name, as it is shown and as the core folds it, which is how hits are
/// ordered by name.
#[derive(Debug, Default)]
pub struct ItemName {
    /// The name as the release gives it.
    pub name: String,
    /// The name folded, as the core compares names.
    pub folded: String,
}

impl Searchable {
    /// Join a game's search rows of a release, each item's and printing's fields as the
    /// release kept them whole and every other name an item goes by, as the core joins them,
    /// and fold each row's text.
    pub fn join(
        game: &str,
        release: String,
        items: Vec<(String, String, Value)>,
        names: Vec<(String, String)>,
        printings: Vec<(String, String, Value)>,
    ) -> Result<Self> {
        let item_names = items
            .iter()
            .map(|(item_id, name, _)| {
                let named = ItemName {
                    folded: riffle_core_names::fold(name),
                    name: name.clone(),
                };
                (item_id.clone(), named)
            })
            .collect();
        let items = items
            .into_iter()
            .map(|(item_id, name, fields)| {
                table_row(
                    fields,
                    [
                        ("item_id", item_id),
                        ("name", name),
                        ("game_id", game.to_owned()),
                    ],
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let names = names
            .into_iter()
            .map(|(item_id, name)| {
                table_row(
                    Value::Null,
                    [
                        ("item_id", item_id),
                        ("name", name),
                        ("game_id", game.to_owned()),
                    ],
                )
            })
            .collect::<Result<Vec<_>>>()?;
        let printings = printings
            .into_iter()
            .map(|(product_id, item_id, fields)| {
                let own = [
                    ("item_id", item_id),
                    ("product_id", product_id),
                    ("game_id", game.to_owned()),
                ];
                table_row(fields, own)
            })
            .collect::<Result<Vec<_>>>()?;
        let dataset =
            riffle_core_query::search_dataset(game, Some(release), &items, &printings, &names);
        Ok(Self {
            item_of: dataset
                .products
                .into_iter()
                .map(|product| (product.product_id, product.item_id))
                .collect(),
            rows: dataset.rows.into_iter().map(FoldedRow::new).collect(),
            names: item_names,
        })
    }
}

/// A row of a search table for the core: its fields as the release kept them, and the
/// columns it has of its own.
fn table_row(fields: Value, own: [(&str, String); 3]) -> Result<TableRow> {
    let mut columns = HashMap::new();
    if let Value::Object(fields) = fields {
        for (name, value) in &fields {
            // Every field was read when the release was loaded, so one that cannot be read
            // now is a fault here, not in the release.
            let read = field(value)
                .map_err(|error| Problem::internal(format!("the search field {name}: {error}")))?;
            if let Some(read) = read {
                columns.insert(name.clone(), read);
            }
        }
    }
    for (name, value) in own {
        columns.insert(name.to_owned(), CoreValue::Text(value));
    }
    Ok(TableRow { columns })
}

/// A search field as the core reads it, or nothing for one with no value. A list's or a
/// map's entries with no value are left out, as a row leaves out a column with none; any
/// other value the core cannot read is an error.
fn field(value: &Value) -> serde_json::Result<Option<CoreValue>> {
    let present = match value {
        Value::Null => return Ok(None),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .filter(|item| !item.is_null())
                .cloned()
                .collect(),
        ),
        Value::Object(entries) => Value::Object(
            entries
                .iter()
                .filter(|(_, entry)| !entry.is_null())
                .map(|(key, entry)| (key.clone(), entry.clone()))
                .collect(),
        ),
        other => other.clone(),
    };
    serde_json::from_value(present).map(Some)
}

/// Whether the core can read every field of a published search row, which a release is
/// checked with as it is loaded.
fn readable(row: &Map<String, Value>) -> std::result::Result<(), String> {
    for (name, value) in row {
        field(value).map_err(|error| format!("the field {name} cannot be searched: {error}"))?;
    }
    Ok(())
}

// A day as `YYYY-MM-DD`, as the description of the routes says.
time::serde::format_description!(day, Date, "[year]-[month]-[day]");

/// The release being served and the terms its data is shown under.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ReleaseView {
    /// The release's version.
    pub release: String,
    /// When the release was made, as its manifest says.
    #[serde(with = "time::serde::rfc3339::option")]
    pub created: Option<OffsetDateTime>,
    /// When this service loaded it.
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

/// A game the release covers.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Game {
    /// The game's id, such as `mtg`.
    pub game_id: String,
    /// The game's name.
    pub name: String,
    /// The kinds of thing the game has, such as `card`.
    pub components: Vec<String>,
    /// Where the game is played, such as `paper` and `mtgo`.
    pub markets: Vec<String>,
    /// The finishes a printing of the game may have, such as `nonfoil` and `foil`.
    pub finishes: Vec<String>,
}

/// A set of a game: a release of its products under one name.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Set {
    /// The set's id, the same in every release.
    pub set_id: String,
    /// The code the publisher prints, such as `LEA`.
    pub code: String,
    /// The set's name.
    pub name: String,
    /// What kind of set it is, as its game names kinds, such as `core`.
    pub set_type: Option<String>,
    /// The day it came out, as `YYYY-MM-DD`.
    #[serde(with = "day::option")]
    pub released_at: Option<Date>,
    /// How many cards it has: the distinct collector numbers among the printings the release
    /// holds now. Empty where it holds none.
    pub card_count: Option<i32>,
}

/// One printing of an item: what a person holds a copy of.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Printing {
    /// The printing's id, which prices and collections name it by.
    pub product_id: String,
    /// The item it is a printing of.
    pub item_id: String,
    /// The set it was printed in.
    pub set_id: Option<String>,
    /// Its number in the set, as printed.
    pub collector_number: String,
    /// The language it was printed in, as a code such as `en`.
    pub lang: String,
    /// Its rarity, as its game names rarities.
    pub rarity: Option<String>,
    /// The finishes it was printed in.
    pub finishes: Vec<String>,
    /// The artwork it carries, shared by every printing of the same art.
    pub illustration_id: Option<String>,
    /// Where its picture is, at the source that may show it.
    pub image_url: Option<String>,
}

/// A ruling on an item.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Ruling {
    /// The day it was published, as `YYYY-MM-DD`.
    #[serde(with = "day")]
    pub published_at: Date,
    /// Who published it.
    pub source: String,
    /// What it says.
    pub text: String,
}

/// Whether an item may be played in a format.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Legality {
    /// The format, such as `modern`.
    pub format: String,
    /// The market the status holds in, such as `paper`.
    pub market: String,
    /// The status, such as `legal`, `restricted`, or `banned`.
    pub status: String,
}

/// An item with everything the release says of it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ItemView {
    /// The item itself.
    #[serde(flatten)]
    pub item: Item,
    /// Its printings, by product id.
    pub printings: Vec<Printing>,
    /// Its rulings, oldest first.
    pub rulings: Vec<Ruling>,
    /// Its status in each format and market.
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
    let (release, sets) = catalog.sets(&game).await?;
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
