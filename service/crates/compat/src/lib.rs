//! Compatibility adapters: Riffle's release data answered in the shapes developers already
//! code against, so a program written for an API that closed or turned paid switches by
//! changing its base address (ADR 0037, feature 82).
//!
//! Each adapter is versioned by its path and imitates one API: pokemontcg.io's v2 for
//! Pokémon, Scryfall's card object for Magic, and YGOPRODeck's `cardinfo` for Yu-Gi-Oh!.
//! Everything an adapter answers is read from the release being served, through the catalog
//! and market areas, so it holds only what the publish step allowed and republishes no
//! source as it was. A field the release has no column for is left out of a card, never
//! made up, and an API's field that names a shop is filled only from that shop's prices.
//!
//! Every adapter is under the API's deprecation policy: once announced as retiring in
//! [`ANNOUNCED`], each of its answers carries `Deprecation` and `Sunset` for the notice
//! period, after which it answers `410 Gone` and says where to go instead.

#![forbid(unsafe_code)]

mod lucene;
pub mod pokemontcg;
pub mod scryfall;
mod source;
pub mod ygoprodeck;

#[cfg(test)]
mod fixtures;

use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use riffle_core_api::Value as Column;
use riffle_service_catalog::{Searchable, Set};
use riffle_service_kernel::Problem;
use riffle_service_kernel::deprecation::{self, Retiring};
use riffle_service_limits::{self as limits, Budget};
use serde_json::{Map, Number, Value};
use time::OffsetDateTime;
use url::{Url, form_urlencoded};
use utoipa_axum::router::OpenApiRouter;

pub use source::{Live, Source};

/// One adapter: its name, the path it is served under, and the game it answers for.
#[derive(Clone, Copy, Debug)]
pub struct Adapter {
    pub name: &'static str,
    pub path: &'static str,
    pub game: &'static str,
}

/// Every adapter, in the order the design lists them.
pub const ADAPTERS: [Adapter; 3] = [pokemontcg::ADAPTER, scryfall::ADAPTER, ygoprodeck::ADAPTER];

/// The adapters announced as retiring, by name, each with when it was announced and where to
/// go instead. Each is served for the notice period after (ADR 0037). None is retiring.
pub const ANNOUNCED: &[(&str, OffsetDateTime, &str)] = &[];

/// The adapters, as the binary holds them.
#[derive(Clone)]
pub struct Compat {
    source: Arc<dyn Source>,
    /// The API's public address, which the links in an answer start with.
    address: Arc<str>,
}

impl Compat {
    /// The adapters over what they read, served at an address.
    pub fn new(source: Arc<dyn Source>, address: &Url) -> Self {
        Self {
            source,
            address: address.as_str().trim_end_matches('/').into(),
        }
    }

    /// Every adapter's routes, held to a budget, with the retirements of [`ANNOUNCED`].
    pub fn router(&self, budget: Budget) -> OpenApiRouter {
        self.announcing(ANNOUNCED)
            .layer(from_fn_with_state(budget, limits::enforce))
    }

    /// Every adapter's routes, those announced as retiring marked so on every answer.
    pub fn announcing(&self, announced: &[(&str, OffsetDateTime, &'static str)]) -> OpenApiRouter {
        ADAPTERS
            .iter()
            .fold(OpenApiRouter::new(), |routes, adapter| {
                let own = match adapter.name {
                    "pokemontcg" => pokemontcg::router(),
                    "scryfall" => scryfall::router(),
                    _ => ygoprodeck::router(),
                }
                .with_state(self.clone());
                let own = match announced.iter().find(|(name, ..)| *name == adapter.name) {
                    Some((_, at, instead)) => own.layer(from_fn_with_state(
                        Retiring::announced(*at, instead),
                        deprecation::announce,
                    )),
                    None => own,
                };
                routes.nest(adapter.path, own)
            })
    }

    /// The address of a path of the API, with a query.
    fn link(&self, path: &str, query: &[(&str, String)]) -> String {
        let mut link = format!("{}{path}", self.address);
        if !query.is_empty() {
            link.push('?');
            link.push_str(
                &form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(query)
                    .finish(),
            );
        }
        link
    }
}

/// Why an adapter did not answer: a refusal in the imitated API's own shape, or a failure
/// of the service's, which is a problem document as everywhere else in the API.
#[derive(Debug)]
pub(crate) enum Refusal {
    Shaped(StatusCode, Value),
    Failed(Problem),
}

impl From<Problem> for Refusal {
    fn from(problem: Problem) -> Self {
        Self::Failed(problem)
    }
}

/// An adapter's answer: read from a release, it carries the release's name and may be kept
/// by any cache until the release changes, as every catalog answer may.
pub(crate) fn answer(headers: &HeaderMap, outcome: Result<(String, Value), Refusal>) -> Response {
    match outcome {
        Ok((release, body)) => riffle_service_catalog::released(&release, headers, body),
        Err(Refusal::Shaped(status, body)) => (status, Json(body)).into_response(),
        Err(Refusal::Failed(problem)) => problem.into_response(),
    }
}

/// The pairs of a request's query, in order.
pub(crate) fn pairs(query: Option<&str>) -> Vec<(String, String)> {
    form_urlencoded::parse(query.unwrap_or_default().as_bytes())
        .into_owned()
        .collect()
}

/// One printing, as the search rows of a release hold it.
pub(crate) struct Printing<'a> {
    pub(crate) product: &'a str,
    pub(crate) item: &'a str,
    /// The item's own name.
    pub(crate) name: &'a str,
    fields: &'a HashMap<String, Column>,
}

impl<'a> Printing<'a> {
    pub(crate) fn text(&self, field: &str) -> Option<&'a str> {
        match self.fields.get(field)? {
            Column::Text(text) if !text.is_empty() => Some(text),
            _ => None,
        }
    }

    pub(crate) fn number(&self, field: &str) -> Option<f64> {
        match self.fields.get(field)? {
            Column::Integer(number) => Some(*number as f64),
            Column::Number(number) => Some(*number),
            Column::Text(text) => text.parse().ok(),
            _ => None,
        }
    }

    /// A list the printing has, even an empty one, which says something a missing one does
    /// not: a colourless card has no colours.
    pub(crate) fn list(&self, field: &str) -> Option<&'a [String]> {
        match self.fields.get(field)? {
            Column::Texts(texts) => Some(texts),
            _ => None,
        }
    }

    pub(crate) fn texts(&self, field: &str) -> &'a [String] {
        self.list(field).unwrap_or_default()
    }

    pub(crate) fn map(&self, field: &str) -> Option<&'a HashMap<String, String>> {
        match self.fields.get(field)? {
            Column::Map(map) => Some(map),
            _ => None,
        }
    }

    /// Every name the item goes by, its own first.
    pub(crate) fn names(&self) -> &'a [String] {
        self.texts("name")
    }

    /// The code of the printing's set, in lower case.
    pub(crate) fn set(&self) -> Option<&'a str> {
        self.text("set")
    }
}

/// What a release holds of one game, as the adapters read it.
pub(crate) struct Read {
    pub(crate) release: String,
    pub(crate) rows: Arc<Searchable>,
    pub(crate) sets: Vec<Set>,
}

impl Read {
    pub(crate) async fn of(compat: &Compat, game: &str) -> Result<Self, Problem> {
        let (release, rows) = compat.source.rows(game).await?;
        let sets = compat.source.sets(game).await?;
        Ok(Self {
            release,
            rows,
            sets,
        })
    }

    pub(crate) fn release(&self) -> Release<'_> {
        Release {
            printings: printings(&self.rows),
            sets: self
                .sets
                .iter()
                .map(|set| (set.code.to_lowercase(), set))
                .collect(),
        }
    }
}

/// A game's printings, and its sets by the code a printing names its set by.
pub(crate) struct Release<'a> {
    pub(crate) printings: Vec<Printing<'a>>,
    sets: HashMap<String, &'a Set>,
}

impl<'a> Release<'a> {
    pub(crate) fn set_of(&self, printing: &Printing) -> Option<&'a Set> {
        printing.set().and_then(|code| self.sets.get(code)).copied()
    }
}

/// Which of two printings of an item stands for it: the newest, then the first by product.
pub(crate) fn preferred(one: &Printing, other: &Printing) -> Ordering {
    other
        .text("date")
        .cmp(&one.text("date"))
        .then_with(|| one.product.cmp(other.product))
}

/// Every printing of the rows, in the order of their products.
fn printings(rows: &Searchable) -> Vec<Printing<'_>> {
    rows.rows
        .iter()
        .map(|folded| folded.row())
        .filter_map(|row| {
            let item = rows.item_of.get(&row.id)?;
            Some(Printing {
                product: &row.id,
                item,
                name: rows.names.get(item).map_or("", |named| named.name.as_str()),
                fields: &row.fields,
            })
        })
        .collect()
}

/// How a column of the release is written in an imitated shape.
#[derive(Clone, Copy, Debug)]
pub(crate) enum As {
    /// Text as it is.
    Text,
    /// Text in capitals.
    Capital,
    /// Text, one entry a line.
    Lines,
    /// A whole number.
    Whole,
    /// A number with its fraction.
    Decimal,
    /// A number written as text, without a fraction when it has none.
    Spelled,
    /// A list of texts.
    Texts,
    /// A list of texts in capitals.
    Capitals,
    /// A list of whole numbers, from texts.
    Wholes,
}

/// Write columns of a printing into a shaped object: each as the imitated name, from the
/// column, in its form. A column the printing has no value for is left out.
pub(crate) fn copy(
    shaped: &mut Map<String, Value>,
    printing: &Printing,
    fields: &[(&str, &str, As)],
) {
    for (name, column, form) in fields {
        let value = match form {
            As::Text => printing.text(column).map(Value::from),
            As::Capital => printing.text(column).map(|text| text.to_uppercase().into()),
            As::Lines => printing
                .text(column)
                .map(|text| text.lines().collect::<Vec<_>>().into()),
            #[allow(
                clippy::cast_possible_truncation,
                reason = "a whole field drops the fraction, and a float's cast saturates"
            )]
            As::Whole => printing.number(column).map(|number| (number as i64).into()),
            As::Decimal => printing
                .number(column)
                .and_then(Number::from_f64)
                .map(Value::Number),
            As::Spelled => printing.number(column).map(|number| spelled(number).into()),
            As::Texts => printing.list(column).map(|texts| texts.to_vec().into()),
            As::Capitals => printing.list(column).map(|texts| {
                let capitals: Vec<String> = texts.iter().map(|text| text.to_uppercase()).collect();
                capitals.into()
            }),
            As::Wholes => printing.list(column).map(|texts| {
                let wholes: Vec<i64> = texts.iter().filter_map(|text| text.parse().ok()).collect();
                wholes.into()
            }),
        };
        if let Some(value) = value {
            shaped.insert((*name).to_owned(), value);
        }
    }
}

/// A number as text, without a fraction when it has none, as Rust writes a float.
fn spelled(number: f64) -> String {
    number.to_string()
}

/// A decimal price as a JSON number, as pokemontcg.io writes prices.
pub(crate) fn decimal(price: &str) -> Option<Value> {
    price
        .parse::<f64>()
        .ok()
        .and_then(Number::from_f64)
        .map(Value::Number)
}

/// A decimal price as text with two places, as Scryfall and YGOPRODeck write prices.
pub(crate) fn cents(price: &str) -> Option<String> {
    price.parse::<f64>().ok().map(|price| format!("{price:.2}"))
}

/// The order of two values of a shaped field, rising or falling: numbers by size, and texts,
/// or numbers written as text, without regard to case. A value that is missing comes last
/// either way, as the imitated APIs put a card without a price after those with one.
pub(crate) fn compare(one: Option<&Value>, other: Option<&Value>, falling: bool) -> Ordering {
    let number = |value: &Value| match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    };
    match (one, other) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(one), Some(other)) => {
            let order = match (number(one), number(other)) {
                (Some(one), Some(other)) => one.total_cmp(&other),
                _ => {
                    let text = |value: &Value| value.as_str().unwrap_or_default().to_lowercase();
                    text(one).cmp(&text(other))
                }
            };
            if falling { order.reverse() } else { order }
        }
    }
}

/// The lowest price of each product at a vendor, in a currency, by its finish.
pub(crate) async fn prices(
    source: &dyn Source,
    game: &str,
    (vendor, currency): (&str, &str),
    products: &[String],
) -> Result<HashMap<(String, String), String>, Problem> {
    let prices = source.prices(game, vendor, currency, products).await?;
    Ok(prices
        .into_iter()
        .map(|price| ((price.product_id, price.finish), price.price))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixtures;

    #[test]
    fn a_number_is_spelled_without_a_fraction_it_does_not_have() {
        assert_eq!(spelled(3.0), "3");
        assert_eq!(spelled(0.5), "0.5");
        assert_eq!(cents("1.230000").as_deref(), Some("1.23"));
        assert_eq!(decimal("20.010000"), Some(serde_json::json!(20.01)));
    }

    #[tokio::test]
    async fn an_adapter_announced_as_retiring_says_so_on_every_answer() {
        let compat = fixtures::compat("scryfall");
        // Announced now, so the test never passes the sunset.
        let announced = OffsetDateTime::now_utc();
        let routes = compat.announcing(&[("scryfall", announced, "/v1/catalog")]);
        let (status, headers, _) =
            fixtures::send(routes, "/compat/scryfall/cards/m10-lightning-bolt").await;
        assert_eq!(status, StatusCode::OK);
        for (name, value) in Retiring::announced(announced, "/v1/catalog").headers() {
            assert_eq!(headers[name], value);
        }
        let (_, others, _) = fixtures::send(
            compat.announcing(&[]),
            "/compat/scryfall/cards/m10-lightning-bolt",
        )
        .await;
        assert!(others.get("deprecation").is_none());
    }
}
