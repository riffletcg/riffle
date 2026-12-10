//! The fixture sets: for each adapter, a small release of its game, what each of a set of
//! requests is answered with, and a schema of the imitated API's answers written from its
//! public documentation. Every answer must be the one the fixture gives and fit the schema,
//! so an adapter keeps both to its own data and to the shape programs written for the
//! imitated API read.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use axum::body::Body;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use riffle_service_catalog::{RELEASE_HEADER, Searchable, Set};
use riffle_service_kernel::Result;
use riffle_service_market::SellPrice;
use serde_json::{Value, json};
use tower::ServiceExt;
use url::Url;
use utoipa_axum::router::OpenApiRouter;

use crate::{ADAPTERS, Compat, Source};

/// The API's address in the fixtures, the one it is served at (decision 6).
const ADDRESS: &str = "https://api.riffle.gg";

fn file(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("fixtures")
        .join(name);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

/// A release of one game, read from a fixture rather than the database.
struct Fixture {
    release: String,
    rows: Arc<Searchable>,
    sets: Value,
    pictures: HashMap<String, String>,
    prices: Vec<Value>,
}

impl Fixture {
    fn new(game: &str, fixture: &Value) -> Self {
        // A table's rows, each split into the columns the catalog keeps apart and its
        // fields, as the database holds them.
        let table = |name: &str, apart: [&str; 2]| -> Vec<(String, String, Value)> {
            let rows = fixture[name].as_array().into_iter().flatten();
            rows.map(|row| {
                let mut fields = row.as_object().cloned().unwrap_or_default();
                let mut take = |column: &str| match fields.remove(column) {
                    Some(Value::String(text)) => text,
                    _ => String::new(),
                };
                (take(apart[0]), take(apart[1]), Value::Object(fields))
            })
            .collect()
        };
        let release = fixture["release"]
            .as_str()
            .expect("a fixture names its release")
            .to_owned();
        let names = table("names", ["item_id", "name"])
            .into_iter()
            .map(|(item, name, _)| (item, name))
            .collect();
        let rows = Searchable::join(
            game,
            release.clone(),
            table("items", ["item_id", "name"]),
            names,
            table("printings", ["product_id", "item_id"]),
        )
        .expect("the fixture's rows join");
        Self {
            release,
            rows: Arc::new(rows),
            sets: fixture["sets"].clone(),
            pictures: serde_json::from_value(fixture["pictures"].clone()).unwrap_or_default(),
            prices: fixture["prices"].as_array().cloned().unwrap_or_default(),
        }
    }
}

#[async_trait::async_trait]
impl Source for Fixture {
    async fn rows(&self, _game: &str) -> Result<(String, Arc<Searchable>)> {
        Ok((self.release.clone(), self.rows.clone()))
    }

    async fn sets(&self, _game: &str) -> Result<Vec<Set>> {
        Ok(serde_json::from_value(self.sets.clone()).expect("the fixture's sets are sets"))
    }

    async fn pictures(&self, _game: &str, products: &[String]) -> Result<HashMap<String, String>> {
        Ok(products
            .iter()
            .filter_map(|product| Some((product.clone(), self.pictures.get(product)?.clone())))
            .collect())
    }

    async fn prices(
        &self,
        _game: &str,
        vendor: &str,
        currency: &str,
        products: &[String],
    ) -> Result<Vec<SellPrice>> {
        Ok(self
            .prices
            .iter()
            .filter(|price| price["vendor"] == vendor && price["currency"] == currency)
            .filter(|price| {
                products
                    .iter()
                    .any(|product| price["product_id"] == product.as_str())
            })
            .map(|price| {
                let text = |name: &str| price[name].as_str().unwrap_or_default().to_owned();
                SellPrice {
                    product_id: text("product_id"),
                    finish: text("finish"),
                    price: text("price"),
                }
            })
            .collect())
    }
}

/// An adapter's fixture release, served at the API's address.
pub(crate) fn compat(adapter: &str) -> Compat {
    let game = ADAPTERS
        .iter()
        .find(|known| known.name == adapter)
        .expect("the adapter is one")
        .game;
    let fixture = Fixture::new(game, &file(&format!("{adapter}.json")));
    Compat::new(
        Arc::new(fixture),
        &Url::parse(ADDRESS).expect("the address is one"),
    )
}

/// Send a request for a path, and read its status, headers, and body.
pub(crate) async fn send(routes: OpenApiRouter, path: &str) -> (StatusCode, HeaderMap, Value) {
    let (router, _) = routes.split_for_parts();
    let request = Request::get(path)
        .body(Body::empty())
        .expect("the request can be made");
    let response = router
        .oneshot(request)
        .await
        .expect("a router always answers");
    let (parts, body) = response.into_parts();
    let bytes = body
        .collect()
        .await
        .expect("the body can be read")
        .to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (parts.status, parts.headers, body)
}

/// Run an adapter's fixture set: each request is answered as the fixture says, and the
/// answer fits the shape the case names in the adapter's schema.
async fn run(adapter: &str) {
    let compat = compat(adapter);
    let fixture = file(&format!("{adapter}.json"));
    let schema = file(&format!("{adapter}.schema.json"));
    let cases = fixture["cases"].as_array().expect("a fixture has cases");
    assert!(!cases.is_empty());
    for case in cases {
        let path = case["path"].as_str().expect("a case names a path");
        let (status, headers, body) = send(compat.announcing(&[]), path).await;
        assert_eq!(status.as_u16(), case["status"], "{path}");
        assert_eq!(
            body,
            case["body"],
            "{path}: {}",
            serde_json::to_string_pretty(&body).unwrap_or_default()
        );
        if status == StatusCode::OK {
            assert_eq!(
                headers[RELEASE_HEADER],
                fixture["release"].as_str().unwrap_or_default(),
                "{path}"
            );
        }
        let shape = case["shape"].as_str().expect("a case names its shape");
        let mut named = schema.clone();
        named["$ref"] = json!(format!("#/$defs/{shape}"));
        let validator = jsonschema::validator_for(&named).expect("the schema is one");
        let errors: Vec<String> = validator
            .iter_errors(&body)
            .map(|error| format!("{} at {}", error, error.instance_path()))
            .collect();
        assert!(
            errors.is_empty(),
            "{path} does not fit {shape}: {errors:#?}"
        );
    }
}

#[tokio::test]
async fn pokemontcg_answers_its_fixture_set_in_its_shape() {
    run("pokemontcg").await;
}

#[tokio::test]
async fn scryfall_answers_its_fixture_set_in_its_shape() {
    run("scryfall").await;
}

#[tokio::test]
async fn ygoprodeck_answers_its_fixture_set_in_its_shape() {
    run("ygoprodeck").await;
}
