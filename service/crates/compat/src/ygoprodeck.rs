//! YGOPRODeck's `cardinfo`, version 7, for Yu-Gi-Oh!: its filters, its sorts, its pages
//! with `num` and `offset`, and its errors (https://ygoprodeck.com/api-guide/, read
//! 2026-12-07).
//!
//! A card is an item, with each of its printings in `card_sets`. Its id is the passcode the
//! release gives it. Its `tcgplayer_price` and `cardmarket_price` are the lowest of those
//! shops' newest prices for any of its printings, and each printing's `set_price` is its own
//! lowest at TCGplayer; the other shops YGOPRODeck names have no prices in the release. The
//! filters that read what only YGOPRODeck keeps (views, staples, formats, Konami's ids, dates
//! by region, other languages, and `misc`) are refused, so a program is never answered as if
//! they had been applied.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use axum::extract::{RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use serde_json::{Map, Value, json};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::{
    Adapter, As, Compat, Printing, Read, Refusal, Release, answer, cents, compare, copy, pairs,
    preferred, prices,
};

pub const ADAPTER: Adapter = Adapter {
    name: "ygoprodeck",
    path: "/compat/ygoprodeck/api/v7",
    game: "yugioh",
};

/// The columns of the release a card is given, by the name YGOPRODeck gives each.
const FIELDS: &[(&str, &str, As)] = &[
    ("id", "passcode", As::Whole),
    ("type", "type", As::Text),
    ("frameType", "frame_type", As::Text),
    ("desc", "text", As::Text),
    ("atk", "power", As::Whole),
    ("def", "toughness", As::Whole),
    ("level", "level", As::Whole),
    ("race", "race", As::Text),
    ("attribute", "attribute", As::Capital),
    ("archetype", "archetype", As::Text),
    ("scale", "scale", As::Whole),
    ("linkval", "link", As::Whole),
    ("linkmarkers", "link_markers", As::Texts),
];

/// The lists a card can be limited on, by the format the release names each, and how
/// YGOPRODeck names each status.
const BANLISTS: [(&str, &str); 3] = [("tcg", "ban_tcg"), ("ocg", "ban_ocg"), ("goat", "ban_goat")];
const STATUSES: [(&str, &str); 3] = [
    ("banned", "Banned"),
    ("limited", "Limited"),
    ("semi_limited", "Semi-Limited"),
];

/// YGOPRODeck's parameters that read what only YGOPRODeck keeps.
const NOT_KEPT: [&str; 9] = [
    "konami_id",
    "staple",
    "has_effect",
    "startdate",
    "enddate",
    "dateregion",
    "format",
    "misc",
    "language",
];

pub(crate) fn router() -> OpenApiRouter<Compat> {
    OpenApiRouter::new().routes(routes!(ygoprodeck_cardinfo))
}

/// An error, as YGOPRODeck writes every one: with status 400.
fn refused(message: &str) -> Refusal {
    Refusal::Shaped(StatusCode::BAD_REQUEST, json!({ "error": message }))
}

/// A card as it is shaped before its pictures and prices are read, with what those are read
/// for.
struct Entry {
    card: Value,
    /// The product of each of the card's `card_sets`, in order.
    printed: Vec<String>,
    products: Vec<String>,
    /// The day its newest printing was released.
    newest: Option<String>,
}

fn entry(release: &Release, mut printings: Vec<&Printing>) -> Entry {
    printings.sort_by(|one, other| preferred(one, other));
    let first = printings[0];
    let mut card = Map::new();
    card.insert("name".to_owned(), json!(first.name));
    copy(&mut card, first, FIELDS);
    let mut sets = Vec::new();
    let mut printed = Vec::new();
    for printing in &printings {
        if let Some(set) = release.set_of(printing) {
            let number = printing.text("number").unwrap_or_default();
            let mut shaped =
                json!({ "set_name": set.name, "set_code": format!("{}-{number}", set.code) });
            if let Some(rarity) = printing.text("rarity") {
                shaped["set_rarity"] = json!(rarity);
            }
            sets.push(shaped);
            printed.push(printing.product.to_owned());
        }
    }
    if !sets.is_empty() {
        card.insert("card_sets".to_owned(), json!(sets));
    }
    let limited: Map<String, Value> = first
        .map("legalities")
        .into_iter()
        .flatten()
        .filter_map(|(format, status)| {
            let (_, name) = BANLISTS.iter().find(|(known, _)| known == format)?;
            let (_, written) = STATUSES.iter().find(|(known, _)| known == status)?;
            Some(((*name).to_owned(), json!(written)))
        })
        .collect();
    if !limited.is_empty() {
        card.insert("banlist_info".to_owned(), Value::Object(limited));
    }
    Entry {
        card: Value::Object(card),
        printed,
        products: printings
            .iter()
            .map(|printing| printing.product.to_owned())
            .collect(),
        newest: first.text("date").map(str::to_owned),
    }
}

/// Add each card's pictures and prices, which are read only for the cards answered.
async fn dress(compat: &Compat, entries: &mut [Entry]) -> Result<(), Refusal> {
    let products: Vec<String> = entries
        .iter()
        .flat_map(|entry| entry.products.clone())
        .collect();
    let source = &*compat.source;
    let pictures = source.pictures(ADAPTER.game, &products).await?;
    let tcgplayer = prices(source, ADAPTER.game, ("tcgplayer", "USD"), &products).await?;
    let cardmarket = prices(source, ADAPTER.game, ("cardmarket", "EUR"), &products).await?;
    let lowest = |prices: &std::collections::HashMap<(String, String), String>,
                  products: &[String]| {
        prices
            .iter()
            .filter(|((product, _), _)| products.contains(product))
            .filter_map(|(_, price)| price.parse::<f64>().ok())
            .min_by(f64::total_cmp)
            .and_then(|price| cents(&price.to_string()))
    };
    for entry in entries {
        let card = &mut entry.card;
        for (shaped, product) in card["card_sets"]
            .as_array_mut()
            .into_iter()
            .flatten()
            .zip(&entry.printed)
        {
            if let Some(price) = lowest(&tcgplayer, std::slice::from_ref(product)) {
                shaped["set_price"] = json!(price);
            }
        }
        let shown: BTreeSet<&String> = entry
            .products
            .iter()
            .filter_map(|product| pictures.get(product))
            .collect();
        if !shown.is_empty() {
            let images: Vec<Value> = shown
                .into_iter()
                .map(|picture| {
                    let mut image = json!({ "image_url": picture });
                    if let Some(id) = card.get("id") {
                        image["id"] = id.clone();
                    }
                    image
                })
                .collect();
            card["card_images"] = json!(images);
        }
        let mut sold = Map::new();
        for (name, prices) in [
            ("tcgplayer_price", &tcgplayer),
            ("cardmarket_price", &cardmarket),
        ] {
            if let Some(price) = lowest(prices, &entry.products) {
                sold.insert(name.to_owned(), json!(price));
            }
        }
        if !sold.is_empty() {
            card["card_prices"] = json!([sold]);
        }
    }
    Ok(())
}

/// A test of a card: whether it is to be answered.
type Test = Box<dyn Fn(&Value) -> bool + Send + Sync>;

/// A test of a number field, written as a number or as one after `lt`, `lte`, `gt`, or
/// `gte`.
fn numbered(field: &'static str, asked: &str) -> Result<Test, Refusal> {
    let (wanted, test): (&str, fn(Ordering) -> bool) = if let Some(rest) = asked.strip_prefix("lte")
    {
        (rest, Ordering::is_le)
    } else if let Some(rest) = asked.strip_prefix("lt") {
        (rest, Ordering::is_lt)
    } else if let Some(rest) = asked.strip_prefix("gte") {
        (rest, Ordering::is_ge)
    } else if let Some(rest) = asked.strip_prefix("gt") {
        (rest, Ordering::is_gt)
    } else {
        (asked, Ordering::is_eq)
    };
    let wanted: i64 = wanted.parse().map_err(|_| {
        refused(&format!(
            "{field} is a number, which may follow lt, lte, gt, or gte."
        ))
    })?;
    Ok(Box::new(move |card| {
        card[field]
            .as_i64()
            .is_some_and(|held| test(held.cmp(&wanted)))
    }))
}

/// A test that a text field is one of a list, without regard to case.
fn one_of(field: &'static str, asked: &str, separator: char) -> Test {
    let wanted: Vec<String> = asked
        .split(separator)
        .map(|part| part.trim().to_lowercase())
        .collect();
    Box::new(move |card| {
        card[field]
            .as_str()
            .is_some_and(|held| wanted.contains(&held.to_lowercase()))
    })
}

/// Cards and what YGOPRODeck's `cardinfo` filters them by: `name` (several joined by `|`),
/// `fname`, `id` (several joined by commas), `type`, `race`, `attribute`, and `archetype`
/// (each several joined by commas), `atk`, `def`, `level`, `scale`, and `link` (each a number
/// that may follow `lt`, `lte`, `gt`, or `gte`), `linkmarker` (each marker a card must have),
/// `cardset`, and `banlist`; `sort` by `atk`, `def`, `level` (highest first), `name`, `type`,
/// `id`, or `new` (newest first); and `num` with `offset` for a page.
#[utoipa::path(
    get,
    path = "/cardinfo.php",
    tag = "compat",
    params(
        ("name" = Option<String>, Query, description = "Card names, exactly, joined by `|`."),
        ("fname" = Option<String>, Query, description = "Part of a card's name."),
        ("id" = Option<String>, Query, description = "Passcodes, joined by commas."),
        ("type" = Option<String>, Query, description = "Card types, joined by commas."),
        ("atk" = Option<String>, Query, description = "Attack, such as `2500` or `lt2500`."),
        ("def" = Option<String>, Query, description = "Defence, such as `gte2000`."),
        ("level" = Option<String>, Query, description = "Level or rank, such as `lte4`."),
        ("race" = Option<String>, Query, description = "Races, joined by commas."),
        ("attribute" = Option<String>, Query, description = "Attributes, joined by commas."),
        ("link" = Option<String>, Query, description = "Link rating."),
        ("linkmarker" = Option<String>, Query, description = "Link markers, joined by commas."),
        ("scale" = Option<String>, Query, description = "Pendulum scale."),
        ("cardset" = Option<String>, Query, description = "A set's name."),
        ("archetype" = Option<String>, Query, description = "An archetype."),
        ("banlist" = Option<String>, Query, description = "`tcg`, `ocg`, or `goat`."),
        ("sort" = Option<String>, Query, description = "`atk`, `def`, `level`, `name`, `type`, `id`, or `new`."),
        ("num" = Option<u32>, Query, description = "How many cards to answer."),
        ("offset" = Option<u32>, Query, description = "How many cards to pass over first."),
    ),
    responses((status = 200, description = "Cards, in YGOPRODeck's shape.", body = Object))
)]
async fn ygoprodeck_cardinfo(
    State(compat): State<Compat>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    answer(&headers, cardinfo(&compat, query.as_deref()).await)
}

async fn cardinfo(compat: &Compat, query: Option<&str>) -> Result<(String, Value), Refusal> {
    let asked = pairs(query);
    let mut tests: Vec<Test> = Vec::new();
    let (mut sort, mut num, mut offset) = ("name".to_owned(), None, 0);
    let count = |name: &str, value: &str| {
        value
            .parse::<usize>()
            .map_err(|_| refused(&format!("{name} is a whole number.")))
    };
    for (name, value) in &asked {
        let value = value.trim();
        match name.as_str() {
            "name" => tests.push(one_of("name", value, '|')),
            "fname" => {
                let part = value.to_lowercase();
                tests.push(Box::new(move |card| {
                    card["name"]
                        .as_str()
                        .is_some_and(|held| held.to_lowercase().contains(&part))
                }));
            }
            "id" => {
                let wanted = value
                    .split(',')
                    .map(|id| id.trim().parse::<i64>())
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|_| refused("id is passcodes, joined by commas."))?;
                tests.push(Box::new(move |card| {
                    card["id"].as_i64().is_some_and(|id| wanted.contains(&id))
                }));
            }
            "type" | "race" | "attribute" | "archetype" => {
                let field = match name.as_str() {
                    "type" => "type",
                    "race" => "race",
                    "attribute" => "attribute",
                    _ => "archetype",
                };
                tests.push(one_of(field, value, ','));
            }
            "atk" => tests.push(numbered("atk", value)?),
            "def" => tests.push(numbered("def", value)?),
            "level" => tests.push(numbered("level", value)?),
            "scale" => tests.push(numbered("scale", value)?),
            "link" => tests.push(numbered("linkval", value)?),
            "linkmarker" => {
                let wanted: Vec<String> = value
                    .split(',')
                    .map(|marker| marker.trim().to_lowercase())
                    .collect();
                tests.push(Box::new(move |card| {
                    let held: Vec<String> = card["linkmarkers"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_lowercase)
                        .collect();
                    wanted.iter().all(|marker| held.contains(marker))
                }));
            }
            "cardset" => {
                let wanted = value.to_lowercase();
                tests.push(Box::new(move |card| {
                    card["card_sets"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|set| {
                            set["set_name"]
                                .as_str()
                                .is_some_and(|held| held.to_lowercase() == wanted)
                        })
                }));
            }
            "banlist" => {
                let (_, listed) = BANLISTS
                    .iter()
                    .find(|(list, _)| list.eq_ignore_ascii_case(value))
                    .ok_or_else(|| refused("banlist is tcg, ocg, or goat."))?;
                tests.push(Box::new(move |card| {
                    card["banlist_info"].get(*listed).is_some()
                }));
            }
            "sort" => {
                if !["atk", "def", "level", "name", "type", "id", "new"].contains(&value) {
                    return Err(refused("sort is atk, def, level, name, type, id, or new."));
                }
                sort = value.to_owned();
            }
            "num" => num = Some(count("num", value)?).filter(|num| *num > 0),
            "offset" => offset = count("offset", value)?,
            other if NOT_KEPT.contains(&other) => {
                return Err(refused(&format!(
                    "{other} reads what only YGOPRODeck keeps, so it is not taken here."
                )));
            }
            other => {
                return Err(refused(&format!(
                    "{other} is not a parameter cardinfo takes."
                )));
            }
        }
    }

    let read = Read::of(compat, ADAPTER.game).await?;
    let release = read.release();
    let mut items: BTreeMap<&str, Vec<&Printing>> = BTreeMap::new();
    for printing in &release.printings {
        items.entry(printing.item).or_default().push(printing);
    }
    let mut entries: Vec<Entry> = items
        .into_values()
        .map(|printings| entry(&release, printings))
        .filter(|entry| tests.iter().all(|test| test(&entry.card)))
        .collect();
    entries.sort_by(|one, other| {
        let field = |entry: &Entry| entry.card.get(sort.as_str()).cloned();
        let order = match sort.as_str() {
            "new" => other.newest.cmp(&one.newest),
            "atk" | "def" | "level" => compare(field(one).as_ref(), field(other).as_ref(), true),
            _ => compare(field(one).as_ref(), field(other).as_ref(), false),
        };
        order.then_with(|| compare(one.card.get("name"), other.card.get("name"), false))
    });
    let total = entries.len();
    if total == 0 {
        return Err(refused("No card matches your query."));
    }
    let mut page: Vec<Entry> = entries
        .into_iter()
        .skip(offset)
        .take(num.unwrap_or(usize::MAX))
        .collect();
    dress(compat, &mut page).await?;
    let shown = page.len();
    let data: Vec<Value> = page.into_iter().map(|entry| entry.card).collect();
    let mut body = json!({ "data": data });
    if let Some(num) = num {
        let remaining = total.saturating_sub(offset + shown);
        let mut meta = json!({
            "current_rows": shown,
            "total_rows": total,
            "rows_remaining": remaining,
            "total_pages": total.div_ceil(num),
            "pages_remaining": remaining.div_ceil(num),
        });
        if remaining > 0 {
            let next = offset + num;
            let query: Vec<(&str, String)> = asked
                .iter()
                .filter(|(name, _)| name != "offset")
                .map(|(name, value)| (name.as_str(), value.clone()))
                .chain([("offset", next.to_string())])
                .collect();
            meta["next_page"] =
                json!(compat.link(&format!("{}/cardinfo.php", ADAPTER.path), &query));
            meta["next_page_offset"] = json!(next);
        }
        body["meta"] = meta;
    }
    Ok((read.release.clone(), body))
}
