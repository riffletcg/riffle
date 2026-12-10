//! Scryfall's card object, for Magic: a card by its id, by its name, and by its set and
//! collector number, and a search, each as Scryfall answers, with Scryfall's lists of a
//! page and its errors.
//!
//! A card's id is the printing's product id in Riffle, and its `oracle_id` the item's id.
//! The search takes Riffle's search language, which follows Scryfall's, so most searches
//! written for Scryfall read the same. A card's prices are the release's lowest newest price
//! in each currency, by finish, as Scryfall names them. A card's layout, frame, border, and
//! the other fields of Scryfall's own records are not columns of the release, so they are
//! left out.

use std::collections::HashSet;

use axum::extract::{Path, RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use riffle_core_names::fold;
use serde_json::{Map, Value, json};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::{
    Adapter, As, Compat, Printing, Read, Refusal, Release, answer, cents, compare, copy, pairs,
    preferred,
};

pub const ADAPTER: Adapter = Adapter {
    name: "scryfall",
    path: "/compat/scryfall",
    game: "mtg",
};

/// How many cards a page of a search holds, as at Scryfall.
const PAGE: usize = 175;

type Answered = Result<(String, Value), Refusal>;

/// The columns of the release a card is given, by the name Scryfall gives each.
const FIELDS: &[(&str, &str, As)] = &[
    ("lang", "lang", As::Text),
    ("mana_cost", "mana_cost", As::Text),
    ("cmc", "mana_value", As::Decimal),
    ("type_line", "type", As::Text),
    ("oracle_text", "text", As::Text),
    ("power", "power", As::Spelled),
    ("toughness", "toughness", As::Spelled),
    ("loyalty", "loyalty", As::Spelled),
    ("colors", "colors", As::Capitals),
    ("color_identity", "color_identity", As::Capitals),
    ("collector_number", "number", As::Text),
    ("rarity", "rarity", As::Text),
    ("finishes", "finishes", As::Texts),
    ("artist", "artist", As::Text),
];

/// The prices a card names, each by a currency and a finish.
const PRICES: [&str; 6] = ["usd", "usd_foil", "usd_etched", "eur", "eur_foil", "tix"];

/// The rarities in the order Scryfall sorts them.
const RARITIES: [&str; 6] = ["common", "uncommon", "rare", "special", "mythic", "bonus"];

pub(crate) fn router() -> OpenApiRouter<Compat> {
    OpenApiRouter::new()
        .routes(routes!(scryfall_search))
        .routes(routes!(scryfall_named))
        .routes(routes!(scryfall_card))
        .routes(routes!(scryfall_collector))
        .routes(routes!(scryfall_collector_in))
}

/// An error, as Scryfall writes one.
fn refused(status: StatusCode, details: &str) -> Value {
    let code = if status == StatusCode::NOT_FOUND {
        "not_found"
    } else {
        "bad_request"
    };
    json!({ "object": "error", "code": code, "status": status.as_u16(), "details": details })
}

fn not_found(details: &str) -> Refusal {
    Refusal::Shaped(
        StatusCode::NOT_FOUND,
        refused(StatusCode::NOT_FOUND, details),
    )
}

fn bad_request(details: &str) -> Refusal {
    Refusal::Shaped(
        StatusCode::BAD_REQUEST,
        refused(StatusCode::BAD_REQUEST, details),
    )
}

impl Compat {
    fn scryfall_card(&self, release: &Release, printing: &Printing) -> Value {
        let mut card = Map::new();
        card.insert("object".to_owned(), json!("card"));
        card.insert("id".to_owned(), json!(printing.product));
        card.insert("oracle_id".to_owned(), json!(printing.item));
        card.insert("name".to_owned(), json!(printing.name));
        let address = format!("{}/cards/{}", ADAPTER.path, printing.product);
        card.insert("uri".to_owned(), json!(self.link(&address, &[])));
        copy(&mut card, printing, FIELDS);
        let set = release.set_of(printing);
        if let Some(code) = printing.set() {
            card.insert("set".to_owned(), json!(code));
        }
        if let Some(set) = set {
            card.insert("set_id".to_owned(), json!(set.set_id));
            card.insert("set_name".to_owned(), json!(set.name));
            if let Some(kind) = &set.set_type {
                card.insert("set_type".to_owned(), json!(kind));
            }
        }
        let released = printing.text("date").map(str::to_owned).or_else(|| {
            set.and_then(|set| set.released_at)
                .map(|day| day.to_string())
        });
        if let Some(released) = released {
            card.insert("released_at".to_owned(), json!(released));
        }
        if let Some(finishes) = printing.list("finishes") {
            let has = |finish: &str| finishes.iter().any(|held| held == finish);
            card.insert("foil".to_owned(), json!(has("foil")));
            card.insert("nonfoil".to_owned(), json!(has("nonfoil")));
        }
        let legalities: Map<String, Value> = printing
            .map("legalities")
            .into_iter()
            .flatten()
            .filter(|(format, _)| !format.contains('@'))
            .map(|(format, status)| (format.clone(), json!(status)))
            .collect();
        card.insert("legalities".to_owned(), Value::Object(legalities));
        let held = printing.map("prices");
        let prices: Map<String, Value> = PRICES
            .iter()
            .map(|key| {
                let price = held
                    .and_then(|held| held.get(*key))
                    .and_then(|price| cents(price));
                ((*key).to_owned(), json!(price))
            })
            .collect();
        card.insert("prices".to_owned(), Value::Object(prices));
        Value::Object(card)
    }

    /// Cards, with their pictures, which are read only for the cards answered.
    async fn scryfall_cards(
        &self,
        release: &Release<'_>,
        printings: &[&Printing<'_>],
    ) -> Result<Vec<Value>, Refusal> {
        let products: Vec<String> = printings
            .iter()
            .map(|printing| printing.product.to_owned())
            .collect();
        let pictures = self.source.pictures(ADAPTER.game, &products).await?;
        Ok(printings
            .iter()
            .map(|printing| {
                let mut card = self.scryfall_card(release, printing);
                if let Some(picture) = pictures.get(printing.product) {
                    card["image_uris"] = json!({ "normal": picture });
                }
                card
            })
            .collect())
    }

    async fn one_card(&self, read: &Read, find: impl Fn(&Printing) -> bool) -> Answered {
        let release = read.release();
        let mut found: Vec<&Printing> = release
            .printings
            .iter()
            .filter(|printing| find(printing))
            .collect();
        found.sort_by(|one, other| preferred(one, other));
        let printing = found
            .first()
            .ok_or_else(|| not_found("No card was found with that id."))?;
        let [card] = <[Value; 1]>::try_from(self.scryfall_cards(&release, &[*printing]).await?)
            .expect("one card was asked for");
        Ok((read.release.clone(), card))
    }
}

/// Search the cards with Riffle's search language, which follows Scryfall's. `unique` is
/// `cards` for one printing of each card, the newest, or `prints` for every printing;
/// `order` is one of `name`, `set`, `released`, `rarity`, `cmc`, `power`, `toughness`,
/// `usd`, `eur`, and `tix`; and `dir` is `auto`, `asc`, or `desc`.
#[utoipa::path(
    get,
    path = "/cards/search",
    tag = "compat",
    params(
        ("q" = String, Query, description = "The search, such as `t:instant c:r`."),
        ("unique" = Option<String>, Query, description = "`cards`, the default, or `prints`."),
        ("order" = Option<String>, Query, description = "What to order by; `name` unless asked."),
        ("dir" = Option<String>, Query, description = "`auto`, the default, `asc`, or `desc`."),
        ("page" = Option<u32>, Query, description = "The page, from 1, of 175 cards each."),
    ),
    responses((status = 200, description = "A list of cards, in Scryfall's shape.", body = Object))
)]
async fn scryfall_search(
    State(compat): State<Compat>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    answer(&headers, search(&compat, query.as_deref()).await)
}

async fn search(compat: &Compat, query: Option<&str>) -> Answered {
    let asked = pairs(query);
    let get = |name: &str| {
        asked
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let q = get("q")
        .filter(|q| !q.trim().is_empty())
        .ok_or_else(|| bad_request("A search needs q."))?;
    let unique = get("unique").unwrap_or("cards");
    if !["cards", "prints"].contains(&unique) {
        return Err(bad_request("unique is cards or prints."));
    }
    let order = get("order").unwrap_or("name");
    if ![
        "name",
        "set",
        "released",
        "rarity",
        "cmc",
        "power",
        "toughness",
        "usd",
        "eur",
        "tix",
    ]
    .contains(&order)
    {
        return Err(bad_request(
            "order is one of name, set, released, rarity, cmc, power, toughness, usd, eur, and tix.",
        ));
    }
    let dir = get("dir").unwrap_or("auto");
    if !["auto", "asc", "desc"].contains(&dir) {
        return Err(bad_request("dir is auto, asc, or desc."));
    }
    let page: usize = get("page")
        .map_or(Some(1), |page| page.parse().ok().filter(|page| *page >= 1))
        .ok_or_else(|| bad_request("page is a whole number from 1."))?;

    let read = Read::of(compat, ADAPTER.game).await?;
    let query = riffle_core_query::parse(ADAPTER.game, q).map_err(|errors| {
        let warnings: Vec<String> = errors
            .iter()
            .map(|error| format!("{} at {:?}", error.code, error.span))
            .collect();
        let mut body = refused(StatusCode::BAD_REQUEST, "The search cannot be read.");
        body["warnings"] = json!(warnings);
        Refusal::Shaped(StatusCode::BAD_REQUEST, body)
    })?;
    let matched: HashSet<&str> = read
        .rows
        .rows
        .iter()
        .filter(|row| query.matches_folded(row))
        .map(|row| row.row().id.as_str())
        .collect();
    let release = read.release();
    let mut found: Vec<&Printing> = release
        .printings
        .iter()
        .filter(|printing| matched.contains(printing.product))
        .collect();
    if unique == "cards" {
        found.sort_by(|one, other| one.item.cmp(other.item).then_with(|| preferred(one, other)));
        found.dedup_by(|later, kept| later.item == kept.item);
    }
    let mut cards: Vec<Value> = found
        .iter()
        .map(|printing| compat.scryfall_card(&release, printing))
        .collect();
    let key = |card: &Value| -> Option<Value> {
        match order {
            "name" => Some(card["name"].clone()),
            "set" => Some(card["set"].clone()),
            "released" => card.get("released_at").cloned(),
            "rarity" => {
                let rarity = card["rarity"].as_str().unwrap_or_default();
                RARITIES
                    .iter()
                    .position(|known| *known == rarity)
                    .map(|rank| json!(rank))
            }
            "cmc" | "power" | "toughness" => card.get(order).cloned(),
            _ => card["prices"]
                .get(order)
                .filter(|price| !price.is_null())
                .cloned(),
        }
    };
    let descending = dir == "desc" || (dir == "auto" && order == "released");
    cards.sort_by(|one, other| {
        compare(key(one).as_ref(), key(other).as_ref(), descending)
            .then_with(|| compare(one.get("name"), other.get("name"), false))
    });
    let total = cards.len();
    if total == 0 {
        return Err(not_found("No card matched the search."));
    }
    let start = (page - 1) * PAGE;
    if start >= total {
        return Err(not_found("The search has fewer pages."));
    }
    let shown: Vec<&str> = cards[start..total.min(start + PAGE)]
        .iter()
        .filter_map(|card| card["id"].as_str())
        .collect();
    let printings: Vec<&Printing> = shown
        .iter()
        .filter_map(|id| {
            release
                .printings
                .iter()
                .find(|printing| printing.product == *id)
        })
        .collect();
    let data = compat.scryfall_cards(&release, &printings).await?;
    let has_more = start + PAGE < total;
    let mut list =
        json!({ "object": "list", "total_cards": total, "has_more": has_more, "data": data });
    if has_more {
        let next = [
            ("q", q.to_owned()),
            ("unique", unique.to_owned()),
            ("order", order.to_owned()),
            ("dir", dir.to_owned()),
            ("page", (page + 1).to_string()),
        ];
        list["next_page"] = json!(compat.link(&format!("{}/cards/search", ADAPTER.path), &next));
    }
    Ok((read.release.clone(), list))
}

/// One card by its name: `exact` for the name as it is, without regard to case or accents,
/// or `fuzzy` for every word of it in a card's name; with `set`, its printing in that set.
#[utoipa::path(
    get,
    path = "/cards/named",
    tag = "compat",
    params(
        ("exact" = Option<String>, Query, description = "The card's name."),
        ("fuzzy" = Option<String>, Query, description = "Words of the card's name."),
        ("set" = Option<String>, Query, description = "The code of the set to take the printing from."),
    ),
    responses((status = 200, description = "The card, in Scryfall's shape.", body = Object))
)]
async fn scryfall_named(
    State(compat): State<Compat>,
    headers: HeaderMap,
    RawQuery(query): RawQuery,
) -> Response {
    answer(&headers, named(&compat, query.as_deref()).await)
}

async fn named(compat: &Compat, query: Option<&str>) -> Answered {
    let asked = pairs(query);
    let get = |name: &str| {
        asked
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    };
    let set = get("set").map(str::to_lowercase);
    let (wanted, exact) = match (get("exact"), get("fuzzy")) {
        (Some(name), _) => (fold(name), true),
        (None, Some(name)) => (fold(name), false),
        (None, None) => return Err(bad_request("Name a card with exact or fuzzy.")),
    };
    let words = |text: &str| -> Vec<String> {
        text.split(|letter: char| !letter.is_alphanumeric())
            .filter(|word| !word.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let wanted_words = words(&wanted);
    let read = Read::of(compat, ADAPTER.game).await?;
    let release = read.release();
    let in_set =
        |printing: &&Printing| set.as_deref().is_none_or(|set| printing.set() == Some(set));
    let named_exactly =
        |printing: &&Printing| printing.names().iter().any(|name| fold(name) == wanted);
    let mut items: Vec<&str> = release
        .printings
        .iter()
        .filter(in_set)
        .filter(named_exactly)
        .map(|printing| printing.item)
        .collect();
    if items.is_empty() && !exact {
        let resembles = |printing: &&Printing| {
            printing.names().iter().any(|name| {
                let folded = fold(name);
                !wanted_words.is_empty()
                    && wanted_words
                        .iter()
                        .all(|word| folded.contains(word.as_str()))
            })
        };
        items = release
            .printings
            .iter()
            .filter(in_set)
            .filter(resembles)
            .map(|printing| printing.item)
            .collect();
    }
    items.sort_unstable();
    items.dedup();
    match items.as_slice() {
        [] => Err(not_found("No card was found with that name.")),
        [item] => {
            let item = *item;
            compat
                .one_card(&read, |printing| printing.item == item && in_set(&printing))
                .await
        }
        _ => {
            let mut body = refused(
                StatusCode::NOT_FOUND,
                "Too many cards match that name. Add more words to it.",
            );
            body["type"] = json!("ambiguous");
            Err(Refusal::Shaped(StatusCode::NOT_FOUND, body))
        }
    }
}

/// One card, by its id.
#[utoipa::path(
    get,
    path = "/cards/{id}",
    tag = "compat",
    params(("id" = String, Path, description = "The card's id, which is its printing's product id.")),
    responses((status = 200, description = "The card, in Scryfall's shape.", body = Object))
)]
async fn scryfall_card(
    State(compat): State<Compat>,
    headers: HeaderMap,
    Path(id): Path<String>,
) -> Response {
    let outcome: Answered = async {
        let read = Read::of(&compat, ADAPTER.game).await?;
        compat
            .one_card(&read, |printing| printing.product == id)
            .await
    }
    .await;
    answer(&headers, outcome)
}

/// One card, by its set's code and its collector number, in English when it was printed in
/// English.
#[utoipa::path(
    get,
    path = "/cards/{code}/{number}",
    tag = "compat",
    params(
        ("code" = String, Path, description = "The set's code."),
        ("number" = String, Path, description = "The card's collector number in the set."),
    ),
    responses((status = 200, description = "The card, in Scryfall's shape.", body = Object))
)]
async fn scryfall_collector(
    State(compat): State<Compat>,
    headers: HeaderMap,
    Path((code, number)): Path<(String, String)>,
) -> Response {
    answer(&headers, collector(&compat, &code, &number, None).await)
}

/// One card, by its set's code, its collector number, and the language it was printed in.
#[utoipa::path(
    get,
    path = "/cards/{code}/{number}/{lang}",
    tag = "compat",
    params(
        ("code" = String, Path, description = "The set's code."),
        ("number" = String, Path, description = "The card's collector number in the set."),
        ("lang" = String, Path, description = "The language's code, such as `en`."),
    ),
    responses((status = 200, description = "The card, in Scryfall's shape.", body = Object))
)]
async fn scryfall_collector_in(
    State(compat): State<Compat>,
    headers: HeaderMap,
    Path((code, number, lang)): Path<(String, String, String)>,
) -> Response {
    answer(
        &headers,
        collector(&compat, &code, &number, Some(&lang)).await,
    )
}

async fn collector(compat: &Compat, code: &str, number: &str, lang: Option<&str>) -> Answered {
    let code = code.to_lowercase();
    let read = Read::of(compat, ADAPTER.game).await?;
    let printed = |printing: &Printing| {
        printing.set() == Some(code.as_str()) && printing.text("number") == Some(number)
    };
    let release = read.release();
    let english = release
        .printings
        .iter()
        .any(|printing| printed(printing) && printing.text("lang") == Some("en"));
    let lang = lang.or(english.then_some("en"));
    compat
        .one_card(&read, |printing| {
            printed(printing) && lang.is_none_or(|lang| printing.text("lang") == Some(lang))
        })
        .await
}
