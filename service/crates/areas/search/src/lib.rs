//! The search area: the core's search language over the catalog, and an index of what people
//! have made public.
//!
//! A catalog search is evaluated in memory by the same parser and evaluator every client
//! uses, over the rows the catalog area keeps for the release being served, so the service
//! and a client give one answer to one expression. The evaluation runs off the runtime's
//! threads, and an expression that would cost too much is refused before it runs. The public
//! index is fed by other areas' events and never reads their tables: profiles, and public
//! lists with the names of the cards in them. Searching it is public content, refused while
//! its flag is off, and never finds the things of someone the reader blocked or staff closed.

#![forbid(unsafe_code)]

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::middleware::from_fn;
use axum::response::Response;
use riffle_core_api::saturate;
use riffle_core_api::{QueryError, Row, Value as CoreValue};
use riffle_core_query::{Expr, Query, decimal};
use riffle_service_catalog::{Catalog, ItemName, SEARCH, Searchable};
use riffle_service_changes::ROW_CHANGED;
use riffle_service_changes::kinds::LIST_VERSIONS;
use riffle_service_flags::Flags;
use riffle_service_kernel::db::{self, Database, Settings as DatabaseSettings};
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{InPath, InQuery, bounded};
use riffle_service_kernel::{Actor, Problem, Result, UserData, UserId};
use riffle_service_limits::Limiter;
use riffle_service_moderation::Moderation;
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

/// The most an expression may cost, counted as [`cost`] counts it, so that no search holds a
/// thread for long (ADR 0037). It is derived from a measurement: over a hundred thousand rows
/// folded once, one comparison took 11 to 17 ms on one thread (`cargo bench -p
/// riffle-core-query`), about 13 ms in the middle, so forty-eight comparisons take about 0.6 s
/// over Magic's hundred thousand printings at worst.
pub const QUERY_COST_MOST: u32 = 48;

/// The refusal of an expression that costs more than [`QUERY_COST_MOST`].
pub const QUERY_TOO_COSTLY: &str = "search.query_too_costly";

/// The kinds things have in the public index.
const PROFILE: &str = "social.profile";
const LIST: &str = "lists.list";

/// The area whose lists are indexed, and the kind of its rows that are lists.
const LISTS: &str = "lists";

/// The search area, as the binary holds it.
#[derive(Clone)]
pub struct Search {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    catalog: Catalog,
    moderation: Moderation,
    flags: Flags,
}

/// One public thing, as the index keeps it.
struct Entry<'a> {
    kind: &'a str,
    id: Uuid,
    user: Uuid,
    /// The row's id in its owner's space, for a thing that syncs.
    row_id: Option<&'a str>,
    title: String,
    body: String,
    /// What else finds it: the names of the cards in a list.
    contents: String,
    /// A profile's handle, which names its owner in every hit of theirs.
    handle: Option<&'a str>,
}

impl Search {
    /// The area over a database, reading the catalog through its interface and whom a reader
    /// blocked, or staff closed, through moderation's.
    pub fn new(
        database: &DatabaseSettings,
        catalog: Catalog,
        moderation: Moderation,
        flags: Flags,
    ) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                catalog,
                moderation,
                flags,
            }),
        })
    }

    /// The area's routes, to be served under `/v1/search`. Searching what people made public
    /// lists their content, so it is held to the listing limit as well.
    pub fn router(&self) -> OpenApiRouter {
        let public = OpenApiRouter::new()
            .routes(routes!(search_public))
            .route_layer(from_fn(riffle_service_limits::listing));
        OpenApiRouter::new()
            .routes(routes!(search_items))
            .merge(public)
            .with_state(self.clone())
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// Keep a public thing in the index, as it now stands.
    async fn index(&self, entry: Entry<'_>) -> Result<()> {
        sqlx::query!(
            "INSERT INTO public_index (kind, id, user_id, row_id, title, body, contents, handle) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
             ON CONFLICT (kind, id) DO UPDATE SET title = EXCLUDED.title, body = EXCLUDED.body, \
                 contents = EXCLUDED.contents, handle = EXCLUDED.handle",
            entry.kind,
            entry.id,
            entry.user,
            entry.row_id,
            entry.title,
            entry.body,
            entry.contents,
            entry.handle
        )
        .execute(self.inner.db.pool())
        .await?;
        Ok(())
    }

    /// Take a thing that is no longer public out of the index.
    async fn unindex(&self, kind: &str, id: Uuid) -> Result<()> {
        sqlx::query!(
            "DELETE FROM public_index WHERE kind = $1 AND id = $2",
            kind,
            id
        )
        .execute(self.inner.db.pool())
        .await?;
        Ok(())
    }

    /// Keep a profile in step with whether its owner shows it.
    async fn profile_changed(&self, user: Uuid, payload: &Value) -> Result<()> {
        if payload["visible"].as_bool().unwrap_or(false) {
            let handle = text_of(payload, "handle");
            let entry = Entry {
                kind: PROFILE,
                id: user,
                user,
                row_id: None,
                title: format!("{handle} {}", text_of(payload, "display_name")),
                body: text_of(payload, "bio").to_owned(),
                contents: String::new(),
                handle: Some(handle),
            };
            self.index(entry).await
        } else {
            self.unindex(PROFILE, user).await
        }
    }

    /// Keep a list in step with whether it is public and moderation lets it be shown, with
    /// the names of the cards in its latest version. A list the service may no longer read,
    /// or one deleted, says so by having no fields, and leaves the index.
    async fn list_changed(&self, space: Uuid, payload: &Value) -> Result<()> {
        let row_id = text_of(payload, "row_id");
        let id = list_entry(space, row_id);
        let fields = &payload["fields"];
        if fields["visibility"] == "public" && payload["about"]["shown"] != false {
            let body = ["game", "format", "kind"]
                .map(|field| text_of(fields, field))
                .join(" ");
            let entry = Entry {
                kind: LIST,
                id,
                user: space,
                row_id: Some(row_id),
                title: text_of(fields, "name").to_owned(),
                body,
                contents: names(payload),
                handle: None,
            };
            self.index(entry).await
        } else {
            self.unindex(LIST, id).await
        }
    }

    /// Keep the names of the cards in a public list in step with its latest version, which
    /// a new version is. A list that is not public is not in the index, and stays out.
    async fn version_changed(&self, space: Uuid, payload: &Value) -> Result<()> {
        if let Some(list_id) = payload["fields"]["list_id"].as_str() {
            sqlx::query!(
                "UPDATE public_index SET contents = $3 WHERE kind = $1 AND id = $2",
                LIST,
                list_entry(space, list_id),
                names(payload)
            )
            .execute(self.inner.db.pool())
            .await?;
        }
        Ok(())
    }
}

fn text_of<'a>(payload: &'a Value, field: &str) -> &'a str {
    payload[field].as_str().unwrap_or_default()
}

/// A list's id in the index, from its space and its id there.
fn list_entry(space: Uuid, list_id: &str) -> Uuid {
    Uuid::new_v5(&space, list_id.as_bytes())
}

/// The names of the cards a list event says its latest version holds, as one text.
fn names(payload: &Value) -> String {
    payload["about"]["names"]
        .as_array()
        .map(|names| {
            names
                .iter()
                .filter_map(Value::as_str)
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

/// Keeps the public index in step with what other areas say is public: profiles, and lists
/// their owners made public with the names of the cards in them. Seeing an event a second time writes the same row again, or
/// deletes one already gone.
#[async_trait]
impl Consumer for Search {
    fn name(&self) -> &'static str {
        "search.public_index"
    }

    async fn consume(&self, event: &Event) -> Result<()> {
        let payload = &event.payload;
        if let (true, Some(user)) = (event.is("social", "social.profile_changed"), event.user_id) {
            self.profile_changed(user, payload).await?;
        }
        if let (true, true, Some(space)) = (
            event.is(LISTS, ROW_CHANGED),
            payload["entity"] == LISTS,
            event.user_id,
        ) {
            self.list_changed(space, payload).await?;
        }
        if let (true, true, Some(space)) = (
            event.is(LISTS, ROW_CHANGED),
            payload["entity"] == LIST_VERSIONS,
            event.user_id,
        ) {
            self.version_changed(space, payload).await?;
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
    /// The search text, at most 500 characters. An item search's expression may make at most
    /// 48 comparisons, such as `t:creature` or `mv>=3`.
    #[param(max_length = 500)]
    pub q: String,
}

impl Asked {
    fn text(&self) -> Result<&str> {
        bounded("q", &self.q, QUERY_LENGTH_MOST)
    }
}

/// One item a search matched, with what the printings it matched say of it.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct Hit {
    /// The item's id.
    pub item_id: String,
    /// The item's own name.
    pub name: String,
    /// The item's cost as printed, such as `{1}{G}`, for a game that prints one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mana_cost: Option<String>,
    /// The item's type, such as `Creature — Elf Druid`.
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// The codes of the sets the printings matched are in, in capitals, each once.
    pub sets: Vec<String>,
    /// The lowest price of the printings matched in each currency any of them is priced in,
    /// as a decimal string as the release gives it. Only prices of a printing without a
    /// finish count, which the release keys by currency alone (`usd`, not `usd_foil`).
    pub prices: BTreeMap<String, String>,
}

impl Hit {
    /// An item, with what the printings of it a search matched say of it: its cost and type
    /// as the first gives them, their sets, and their lowest prices.
    fn of(item_id: &str, name: &str, printings: &[&Row]) -> Self {
        let mut sets: Vec<String> = Vec::new();
        let mut lowest: BTreeMap<String, (i128, &str)> = BTreeMap::new();
        for printing in printings {
            if let Some(set) = text(printing, "set").map(str::to_uppercase)
                && !sets.contains(&set)
            {
                sets.push(set);
            }
            if let Some(CoreValue::Map(prices)) = printing.fields.get("prices") {
                for (currency, price) in prices {
                    if !currency.contains('_')
                        && let Some(amount) = decimal(price).filter(|amount| *amount > 0)
                    {
                        let held = lowest.entry(currency.clone()).or_insert((amount, price));
                        if amount < held.0 {
                            *held = (amount, price);
                        }
                    }
                }
            }
        }
        let first = printings.first();
        let first_text = |column| first.and_then(|printing| text(printing, column));
        Self {
            item_id: item_id.to_owned(),
            name: name.to_owned(),
            mana_cost: first_text("mana_cost").map(str::to_owned),
            kind: first_text("type").map(str::to_owned),
            sets,
            prices: lowest
                .into_iter()
                .map(|(currency, (_, price))| (currency, price.to_owned()))
                .collect(),
        }
    }
}

/// A column of a row that is text.
fn text<'a>(row: &'a Row, column: &str) -> Option<&'a str> {
    match row.fields.get(column)? {
        CoreValue::Text(text) => Some(text),
        _ => None,
    }
}

/// A page of the items a search matched: those whose name is the name searched for first,
/// then those whose name starts with it, then the rest, each in the order of their names.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Hits {
    /// The release whose data the search read.
    pub release: String,
    /// How many items matched in all.
    pub total: usize,
    /// The page of items.
    #[serde(flatten)]
    pub page: Page<Hit>,
}

/// Search a game's items with the search language, such as `t:creature c:rg cost<=3`.
#[utoipa::path(
    get,
    path = "/{game}/items",
    tag = "search",
    params(("game" = String, Path, description = "The game's code, such as `mtg`."), Asked, PageRequest),
    responses((status = 200, body = Hits, headers(("ETag" = String), ("X-Riffle-Release" = String))))
)]
async fn search_items(
    State(area): State<Search>,
    request: HeaderMap,
    InPath(game): InPath<String>,
    InQuery(asked): InQuery<Asked>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Response> {
    let text = asked.text()?;
    let after: Option<Place> = page.after()?;
    // The text is checked and costed before the rows are fetched, so a mistake costs no read.
    let query = riffle_core_query::parse(&game, text).map_err(refusal)?;
    let cost = cost(&query.expr);
    if cost > QUERY_COST_MOST {
        return Err(
            Problem::invalid(QUERY_TOO_COSTLY, "The search would take too long to run.")
                .with("cost", cost)
                .with("cost_most", QUERY_COST_MOST),
        );
    }
    let catalog = &area.inner.catalog;
    let release = catalog.served(&SEARCH).await?;
    if let Some(unchanged) = riffle_service_catalog::not_modified(&release, &request) {
        return Ok(unchanged);
    }
    let (release, searchable) = catalog.search_rows(&game).await?;
    let size = page.size();
    let (total, placed) = tokio::task::spawn_blocking(move || {
        ranked(
            &query,
            &searchable,
            after.as_ref(),
            saturate::<i64, usize>(size) + 1,
        )
    })
    .await
    .map_err(Problem::internal)?;
    let page = Page::new(placed, size, |(place, _)| place.clone());
    let page = Page {
        items: page.items.into_iter().map(|(_, hit)| hit).collect(),
        next_page_token: page.next_page_token,
    };
    let hits = Hits {
        release: release.clone(),
        total,
        page,
    };
    Ok(riffle_service_catalog::released(&release, &request, hits))
}

/// What an expression costs: 1 for each comparison it may make of a row. The rows are
/// folded once, when they are read, so a comparison with rules text costs about what one with
/// a number does, and every comparison is weighed alike.
pub fn cost(expr: &Expr) -> u32 {
    match expr {
        Expr::All => 0,
        Expr::And(parts) | Expr::Or(parts) => parts.iter().map(cost).sum(),
        Expr::Not(inner) => cost(inner),
        Expr::Term(_) => 1,
    }
}

/// Where a hit stands in a search's answer, as the core places it (`riffle_core_query::place`).
/// A page token names the last hit's place.
type Place = (u8, String, String);

/// The items whose printings a query matches, with how many there are in all and the first
/// `most` after a place, in the core's order.
fn ranked(
    query: &Query,
    searchable: &Searchable,
    after: Option<&Place>,
    most: usize,
) -> (usize, Vec<(Place, Hit)>) {
    let asked = query.asked_name();
    let mut matched: HashMap<&str, Vec<&Row>> = HashMap::new();
    for row in searchable
        .rows
        .iter()
        .filter(|row| query.matches_folded(row))
    {
        if let Some(item) = searchable.item_of.get(&row.row().id) {
            matched.entry(item.as_str()).or_default().push(row.row());
        }
    }
    let total = matched.len();
    let unnamed = ItemName::default();
    let mut placed: Vec<_> = matched
        .into_iter()
        .map(|(item, printings)| {
            let named = searchable.names.get(item).unwrap_or(&unnamed);
            let place = riffle_core_query::place(asked.as_deref(), &named.folded, item);
            (place, named, printings)
        })
        .filter(|(place, _, _)| {
            after
                .is_none_or(|(near, folded, item)| *place > (*near, folded.as_str(), item.as_str()))
        })
        .collect();
    // Only the first of the hits are wanted, so they are found before they are sorted.
    if placed.len() > most {
        placed.select_nth_unstable_by(most, |left, right| left.0.cmp(&right.0));
        placed.truncate(most);
    }
    placed.sort_unstable_by(|left, right| left.0.cmp(&right.0));
    let hits = placed
        .into_iter()
        .map(|((near, folded, item), named, printings)| {
            let place = (near, folded.to_owned(), item.to_owned());
            (place, Hit::of(item, &named.name, &printings))
        })
        .collect();
    (total, hits)
}

/// The refusal of search text the core cannot read, with what it found.
fn refusal(errors: Vec<QueryError>) -> Problem {
    Problem::invalid("search.query_invalid", "The search text cannot be read.").with_errors(&errors)
}

/// One public thing a search matched.
#[derive(Debug, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct PublicHit {
    /// The kind of thing: `social.profile` or `lists.list`.
    pub kind: String,
    /// The thing's id in the index.
    pub id: Uuid,
    /// Whose it is.
    pub user_id: UserId,
    /// For a thing that syncs, such as a list, its id in its owner's space. The space's id is
    /// the owner's user id.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub row_id: Option<String>,
    /// Its title: a profile's handle and name, or a list's name.
    pub title: String,
    /// The handle of its owner's profile, while that profile is public.
    pub handle: Option<String>,
}

/// Search what people have made public, by whole words.
///
/// Profiles are found by their handle, name, and words, and lists by their name, game,
/// format, kind, and the names of the cards in their latest version. Nothing of anyone the
/// reader has blocked, or whose account staff closed, is found.
#[utoipa::path(
    get,
    path = "/public",
    tag = "search",
    params(Asked, PageRequest),
    responses((status = 200, body = Page<PublicHit>))
)]
async fn search_public(
    State(area): State<Search>,
    reader: Option<Actor>,
    InQuery(asked): InQuery<Asked>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<PublicHit>>> {
    area.inner.flags.public_content_on()?;
    let text = asked.text()?;
    let hidden = area
        .inner
        .moderation
        .hidden_from(reader.map(|reader| reader.user))
        .await?;
    let after: Option<(String, Uuid)> = page.after()?;
    let (after_kind, after_id) = after.unzip();
    let hits = sqlx::query_as!(
        PublicHit,
        "SELECT hit.kind, hit.id, hit.user_id, hit.row_id, hit.title, owner.handle FROM public_index hit \
         LEFT JOIN public_index owner ON owner.kind = $5 AND owner.id = hit.user_id \
         WHERE hit.words @@ plainto_tsquery('simple', $1) AND ($2::text IS NULL OR (hit.kind, hit.id) > ($2, $3)) \
         AND hit.user_id <> ALL ($6) \
         ORDER BY hit.kind, hit.id LIMIT $4",
        text,
        after_kind,
        after_id,
        page.size() + 1,
        PROFILE,
        &hidden
    )
    .fetch_all(area.inner.db.pool())
    .await?;
    Ok(Json(Page::new(hits, page.size(), |hit| {
        (hit.kind.clone(), hit.id)
    })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Query {
        riffle_core_query::parse("mtg", text).expect("the text reads")
    }

    #[test]
    fn every_comparison_costs_the_same() {
        assert_eq!(cost(&parsed("mv>=3").expr), 1);
        assert_eq!(cost(&parsed("t:creature c:g").expr), 2);
        assert_eq!(cost(&parsed("o:draw or -(o:discard bolt)").expr), 3);
        let most = vec!["o:a"; QUERY_COST_MOST as usize].join(" ");
        assert_eq!(cost(&parsed(&most).expr), QUERY_COST_MOST);
    }

    #[test]
    fn the_description_states_the_bounds_a_search_is_held_to() {
        let described = serde_json::to_value(Asked::into_params(|| None)).unwrap();
        assert_eq!(described[0]["schema"]["maxLength"], QUERY_LENGTH_MOST);
        let said = described[0]["description"].as_str().unwrap();
        for bound in [u32::try_from(QUERY_LENGTH_MOST).unwrap(), QUERY_COST_MOST] {
            assert!(said.contains(&bound.to_string()), "{said}");
        }
    }

    fn printing(set: &str, prices: &[(&str, &str)]) -> Row {
        let prices = prices
            .iter()
            .map(|(currency, price)| ((*currency).to_owned(), (*price).to_owned()))
            .collect();
        let fields = [
            ("set", CoreValue::Text(set.to_owned())),
            ("mana_cost", CoreValue::Text("{R}".to_owned())),
            ("type", CoreValue::Text("Instant".to_owned())),
            ("prices", CoreValue::Map(prices)),
        ];
        Row {
            id: format!("{set}-bolt"),
            fields: fields
                .into_iter()
                .map(|(column, value)| (column.to_owned(), value))
                .collect(),
        }
    }

    #[test]
    fn a_hit_says_its_cost_type_sets_and_lowest_prices_without_a_finish() {
        let printings = [
            printing(
                "lea",
                &[("usd", "400.00"), ("usd_foil", "1.00"), ("eur", "0")],
            ),
            printing("m10", &[("usd", "1.50"), ("eur", "1.20")]),
            printing("lea", &[("usd", "9.5"), ("eur", "not a price")]),
        ];
        let hit = Hit::of(
            "bolt",
            "Lightning Bolt",
            &printings.iter().collect::<Vec<_>>(),
        );
        assert_eq!(hit.mana_cost.as_deref(), Some("{R}"));
        assert_eq!(hit.kind.as_deref(), Some("Instant"));
        assert_eq!(hit.sets, ["LEA", "M10"]);
        let prices: Vec<(&str, &str)> = hit
            .prices
            .iter()
            .map(|(currency, price)| (currency.as_str(), price.as_str()))
            .collect();
        assert_eq!(prices, [("eur", "1.20"), ("usd", "1.50")]);
        let json = serde_json::to_value(Hit::of("x", "X", &[])).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "item_id": "x", "name": "X", "sets": [], "prices": {} })
        );
    }
}
