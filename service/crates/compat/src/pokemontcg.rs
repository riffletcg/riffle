//! pokemontcg.io's API, version 2, for Pokémon: its cards and sets, its lists of types,
//! subtypes, supertypes, and rarities, its search syntax, its pages, and its errors
//! (https://docs.pokemontcg.io, read 2026-12-07).
//!
//! A card's id is the printing's product id in Riffle, and its set's id the set's. A card's
//! attacks, abilities, weaknesses, and resistances are not columns of the release, so they
//! are left out; its rules are the printing's text, a line each. Its `tcgplayer` and
//! `cardmarket` prices are the lowest of those shops' newest prices in the release, each
//! price's kind named by the printing's finish. Images and prices are not searched.

use std::collections::BTreeSet;

use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use riffle_service_catalog::Set;
use serde_json::{Map, Value, json};
use time::macros::format_description;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::lucene::{self, Query};
use crate::{
    Adapter, As, Compat, Printing, Read, Refusal, Release, answer, compare, copy, decimal, pairs,
    prices,
};

/// What a route answers with, before it is written: the release it read and the body.
type Answered = Result<(String, Value), Refusal>;

pub const ADAPTER: Adapter = Adapter {
    name: "pokemontcg",
    path: "/compat/pokemontcg/v2",
    game: "pokemon",
};

/// The most cards or sets on a page, and how many a page holds unless asked.
const PAGE_MOST: usize = 250;

/// The columns of the release a card is given, by the name pokemontcg.io gives each.
const FIELDS: &[(&str, &str, As)] = &[
    ("supertype", "supertype", As::Text),
    ("subtypes", "subtypes", As::Texts),
    ("level", "level", As::Text),
    ("hp", "hp", As::Spelled),
    ("types", "types", As::Texts),
    ("evolvesFrom", "evolves_from", As::Text),
    ("evolvesTo", "evolves_to", As::Texts),
    ("rules", "text", As::Lines),
    ("retreatCost", "retreat_cost", As::Texts),
    ("convertedRetreatCost", "converted_retreat_cost", As::Whole),
    ("number", "number", As::Text),
    ("artist", "artist", As::Text),
    ("rarity", "rarity", As::Text),
    ("flavorText", "flavor_text", As::Text),
    (
        "nationalPokedexNumbers",
        "national_pokedex_numbers",
        As::Wholes,
    ),
    ("regulationMark", "regulation_mark", As::Text),
];

/// The formats a card's legalities name.
const FORMATS: [&str; 3] = ["standard", "expanded", "unlimited"];

/// The kind of price each finish of a printing is, at TCGplayer and at Cardmarket.
const FINISHES: &[(&str, &str, Option<&str>)] = &[
    ("nonfoil", "normal", Some("lowPrice")),
    ("foil", "holofoil", None),
    (
        "reverse_holofoil",
        "reverseHolofoil",
        Some("reverseHoloLow"),
    ),
    ("first_edition_foil", "1stEditionHolofoil", None),
    ("first_edition", "1stEditionNormal", None),
];

pub(crate) fn router() -> OpenApiRouter<Compat> {
    OpenApiRouter::new()
        .routes(routes!(pokemontcg_cards))
        .routes(routes!(pokemontcg_card))
        .routes(routes!(pokemontcg_sets))
        .routes(routes!(pokemontcg_set))
        .routes(routes!(pokemontcg_types))
        .routes(routes!(pokemontcg_subtypes))
        .routes(routes!(pokemontcg_supertypes))
        .routes(routes!(pokemontcg_rarities))
}

/// An error, as pokemontcg.io writes one.
fn refused(status: StatusCode, message: &str) -> Refusal {
    Refusal::Shaped(
        status,
        json!({ "error": { "message": message, "code": status.as_u16() } }),
    )
}

fn not_found() -> Refusal {
    refused(StatusCode::NOT_FOUND, "Not Found")
}

fn bad_request(why: &str) -> Refusal {
    refused(StatusCode::BAD_REQUEST, &format!("Bad Request. {why}."))
}

/// What a list was asked for: a search, a page, an order, and the fields to keep.
struct Asked {
    query: Option<Query>,
    page: usize,
    page_size: usize,
    order_by: Vec<String>,
    select: Vec<String>,
}

impl Asked {
    fn read(query: Option<&str>) -> Result<Self, Refusal> {
        let mut asked = Self {
            query: None,
            page: 1,
            page_size: PAGE_MOST,
            order_by: Vec::new(),
            select: Vec::new(),
        };
        let listed = |text: &str| {
            text.split(',')
                .map(|part| part.trim().to_owned())
                .filter(|part| !part.is_empty())
                .collect()
        };
        for (name, value) in pairs(query) {
            match name.as_str() {
                "q" => {
                    let query = lucene::parse(&value).map_err(|why| {
                        bad_request(&format!("The q parameter cannot be read: {why}"))
                    })?;
                    asked.query = Some(query);
                }
                "page" => {
                    asked.page = whole(&value)
                        .filter(|page| *page >= 1)
                        .ok_or_else(|| bad_request("page is a whole number from 1"))?
                }
                "pageSize" => {
                    asked.page_size = whole(&value)
                        .filter(|size| (1..=PAGE_MOST).contains(size))
                        .ok_or_else(|| bad_request("pageSize is a whole number from 1 to 250"))?;
                }
                "orderBy" => asked.order_by = listed(&value),
                "select" => asked.select = listed(&value),
                _ => {}
            }
        }
        Ok(asked)
    }

    /// The page asked for of a list: the matches, in the order asked, and how many matched.
    fn page(&self, mut found: Vec<Value>) -> (Vec<Value>, usize) {
        if let Some(query) = &self.query {
            found.retain(|value| query.matches(value));
        }
        found.sort_by(|one, other| {
            self.order_by
                .iter()
                .map(|field| {
                    let (field, falling) = match field.strip_prefix('-') {
                        Some(field) => (field, true),
                        None => (field.as_str(), false),
                    };
                    let first =
                        |value: &Value| lucene::values(value, field).first().copied().cloned();
                    compare(first(one).as_ref(), first(other).as_ref(), falling)
                })
                .find(|order| order.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let total = found.len();
        let page = found
            .into_iter()
            .skip((self.page - 1) * self.page_size)
            .take(self.page_size)
            .collect();
        (page, total)
    }

    /// Keep only the fields asked for, when some were.
    fn select(&self, value: &mut Value) {
        if let Some(fields) = value.as_object_mut().filter(|_| !self.select.is_empty()) {
            fields.retain(|name, _| self.select.contains(name));
        }
    }

    fn envelope(&self, mut page: Vec<Value>, total: usize) -> Value {
        for value in &mut page {
            self.select(value);
        }
        json!({
            "data": page,
            "page": self.page,
            "pageSize": self.page_size,
            "count": page.len(),
            "totalCount": total,
        })
    }
}

fn whole(text: &str) -> Option<usize> {
    text.trim().parse().ok()
}

/// A set, as pokemontcg.io writes one: its total is the count of its cards the release
/// holds.
fn set_object(set: &Set) -> Value {
    let mut shaped = json!({ "id": set.set_id, "name": set.name, "ptcgoCode": set.code });
    if let Some(total) = set.card_count {
        shaped["total"] = json!(total);
    }
    if let Some(day) = set.released_at {
        let written = day
            .format(format_description!("[year]/[month]/[day]"))
            .expect("a day can be written");
        shaped["releaseDate"] = json!(written);
    }
    shaped
}

/// What the cards of a release are made from.
struct Made<'a> {
    release: Release<'a>,
}

impl<'a> Made<'a> {
    fn new(read: &'a Read) -> Self {
        Self {
            release: read.release(),
        }
    }

    fn card(&self, printing: &Printing) -> Value {
        let mut card = Map::new();
        card.insert("id".to_owned(), json!(printing.product));
        card.insert("name".to_owned(), json!(printing.name));
        copy(&mut card, printing, FIELDS);
        // Without columns of its own, a card's supertype and subtypes are read from its type
        // line, the supertype before the dash and what follows as one subtype, since a
        // subtype such as "Stage 2" may have several words.
        if let Some(line) = printing.text("type") {
            let (supertype, subtypes) = line.split_once('—').unwrap_or((line, ""));
            card.entry("supertype")
                .or_insert_with(|| json!(supertype.trim()));
            if !subtypes.trim().is_empty() {
                card.entry("subtypes")
                    .or_insert_with(|| json!([subtypes.trim()]));
            }
        }
        if let Some(set) = self.release.set_of(printing) {
            card.insert("set".to_owned(), set_object(set));
        }
        let legal: Map<String, Value> = printing
            .map("legalities")
            .into_iter()
            .flatten()
            .filter(|(format, _)| FORMATS.contains(&format.as_str()))
            .filter_map(|(format, status)| {
                let status = match status.as_str() {
                    "legal" => "Legal",
                    "banned" => "Banned",
                    _ => return None,
                };
                Some((format.clone(), json!(status)))
            })
            .collect();
        card.insert("legalities".to_owned(), Value::Object(legal));
        Value::Object(card)
    }

    fn cards(&self) -> Vec<Value> {
        self.release
            .printings
            .iter()
            .map(|printing| self.card(printing))
            .collect()
    }
}

/// Add each card's pictures and prices, which are read only for the cards answered.
async fn dress(compat: &Compat, cards: &mut [Value]) -> Result<(), Refusal> {
    let products: Vec<String> = cards
        .iter()
        .filter_map(|card| card["id"].as_str().map(str::to_owned))
        .collect();
    let source = &*compat.source;
    let pictures = source.pictures(ADAPTER.game, &products).await?;
    let tcgplayer = prices(source, ADAPTER.game, ("tcgplayer", "USD"), &products).await?;
    let cardmarket = prices(source, ADAPTER.game, ("cardmarket", "EUR"), &products).await?;
    for card in cards {
        let product = card["id"].as_str().unwrap_or_default().to_owned();
        if let Some(picture) = pictures.get(&product) {
            card["images"] = json!({ "small": picture, "large": picture });
        }
        let mut sold = Map::new();
        let mut low = Map::new();
        for (finish, kind, cardmarket_kind) in FINISHES {
            let key = (product.clone(), (*finish).to_owned());
            if let Some(price) = tcgplayer.get(&key).and_then(|price| decimal(price)) {
                sold.insert((*kind).to_owned(), json!({ "low": price }));
            }
            let at_cardmarket = cardmarket.get(&key).and_then(|price| decimal(price));
            if let (Some(kind), Some(price)) = (cardmarket_kind, at_cardmarket) {
                low.insert((*kind).to_owned(), price);
            }
        }
        if !sold.is_empty() {
            card["tcgplayer"] = json!({ "prices": sold });
        }
        if !low.is_empty() {
            card["cardmarket"] = json!({ "prices": low });
        }
    }
    Ok(())
}

/// Search the cards, a page at a time. `q` takes pokemontcg.io's search syntax, a part of
/// Lucene's; `orderBy` names fields, each with `-` before it to turn its order around; and
/// `select` names the fields to keep.
#[utoipa::path(
    get,
    path = "/cards",
    tag = "compat",
    params(
        ("q" = Option<String>, Query, description = "The search, such as `name:charizard set.id:base1`."),
        ("page" = Option<u32>, Query, description = "The page, from 1."),
        ("pageSize" = Option<u32>, Query, description = "How many cards a page holds, at most 250, which is the default."),
        ("orderBy" = Option<String>, Query, description = "The fields to order by, such as `name,-number`."),
        ("select" = Option<String>, Query, description = "The fields to keep, such as `id,name`."),
    ),
    responses((status = 200, description = "A page of cards, in pokemontcg.io's shape.", body = Object))
)]
async fn pokemontcg_cards(
    State(compat): State<Compat>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    let outcome: Answered = async {
        let asked = Asked::read(query.as_deref())?;
        let read = Read::of(&compat, ADAPTER.game).await?;
        let (mut page, total) = asked.page(Made::new(&read).cards());
        dress(&compat, &mut page).await?;
        Ok((read.release, asked.envelope(page, total)))
    }
    .await;
    answer(&headers, outcome)
}

/// One card, by its id.
#[utoipa::path(
    get,
    path = "/cards/{id}",
    tag = "compat",
    params(
        ("id" = String, Path, description = "The card's id, which is its printing's product id."),
        ("select" = Option<String>, Query, description = "The fields to keep."),
    ),
    responses((status = 200, description = "The card, in pokemontcg.io's shape.", body = Object))
)]
async fn pokemontcg_card(
    State(compat): State<Compat>,
    headers: HeaderMap,
    Path(id): Path<String>,
    RawQuery(query): RawQuery,
) -> Response {
    let outcome: Answered = async {
        let asked = Asked::read(query.as_deref())?;
        let read = Read::of(&compat, ADAPTER.game).await?;
        let made = Made::new(&read);
        let printing = made
            .release
            .printings
            .iter()
            .find(|printing| printing.product == id)
            .ok_or_else(not_found)?;
        let mut cards = [made.card(printing)];
        dress(&compat, &mut cards).await?;
        let [mut card] = cards;
        asked.select(&mut card);
        Ok((read.release.clone(), json!({ "data": card })))
    }
    .await;
    answer(&headers, outcome)
}

/// Search the sets, a page at a time, as the cards are searched.
#[utoipa::path(
    get,
    path = "/sets",
    tag = "compat",
    params(
        ("q" = Option<String>, Query, description = "The search, such as `name:base`."),
        ("page" = Option<u32>, Query, description = "The page, from 1."),
        ("pageSize" = Option<u32>, Query, description = "How many sets a page holds, at most 250, which is the default."),
        ("orderBy" = Option<String>, Query, description = "The fields to order by, such as `-releaseDate`."),
        ("select" = Option<String>, Query, description = "The fields to keep."),
    ),
    responses((status = 200, description = "A page of sets, in pokemontcg.io's shape.", body = Object))
)]
async fn pokemontcg_sets(
    State(compat): State<Compat>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    let outcome: Answered = async {
        let asked = Asked::read(query.as_deref())?;
        let read = Read::of(&compat, ADAPTER.game).await?;
        let (page, total) = asked.page(read.sets.iter().map(set_object).collect());
        Ok((read.release.clone(), asked.envelope(page, total)))
    }
    .await;
    answer(&headers, outcome)
}

/// One set, by its id.
#[utoipa::path(
    get,
    path = "/sets/{id}",
    tag = "compat",
    params(
        ("id" = String, Path, description = "The set's id."),
        ("select" = Option<String>, Query, description = "The fields to keep."),
    ),
    responses((status = 200, description = "The set, in pokemontcg.io's shape.", body = Object))
)]
async fn pokemontcg_set(
    State(compat): State<Compat>,
    headers: HeaderMap,
    Path(id): Path<String>,
    RawQuery(query): RawQuery,
) -> Response {
    let outcome: Answered = async {
        let asked = Asked::read(query.as_deref())?;
        let read = Read::of(&compat, ADAPTER.game).await?;
        let set = read
            .sets
            .iter()
            .find(|set| set.set_id == id)
            .ok_or_else(not_found)?;
        let mut set = set_object(set);
        asked.select(&mut set);
        Ok((read.release.clone(), json!({ "data": set })))
    }
    .await;
    answer(&headers, outcome)
}

/// Every value one field of the cards has, in order.
async fn every(compat: &Compat, headers: &HeaderMap, field: &str) -> Response {
    let outcome: Answered = async {
        let read = Read::of(compat, ADAPTER.game).await?;
        let cards = Made::new(&read).cards();
        let values: BTreeSet<&str> = cards
            .iter()
            .flat_map(|card| lucene::values(card, field))
            .filter_map(Value::as_str)
            .collect();
        Ok((read.release.clone(), json!({ "data": values })))
    }
    .await;
    answer(headers, outcome)
}

/// Every type the cards have.
#[utoipa::path(get, path = "/types", tag = "compat", responses((status = 200, description = "Every type.", body = Object)))]
async fn pokemontcg_types(State(compat): State<Compat>, headers: HeaderMap) -> Response {
    every(&compat, &headers, "types").await
}

/// Every subtype the cards have.
#[utoipa::path(get, path = "/subtypes", tag = "compat", responses((status = 200, description = "Every subtype.", body = Object)))]
async fn pokemontcg_subtypes(State(compat): State<Compat>, headers: HeaderMap) -> Response {
    every(&compat, &headers, "subtypes").await
}

/// Every supertype the cards have.
#[utoipa::path(get, path = "/supertypes", tag = "compat", responses((status = 200, description = "Every supertype.", body = Object)))]
async fn pokemontcg_supertypes(State(compat): State<Compat>, headers: HeaderMap) -> Response {
    every(&compat, &headers, "supertype").await
}

/// Every rarity the cards have.
#[utoipa::path(get, path = "/rarities", tag = "compat", responses((status = 200, description = "Every rarity.", body = Object)))]
async fn pokemontcg_rarities(State(compat): State<Compat>, headers: HeaderMap) -> Response {
    every(&compat, &headers, "rarity").await
}
