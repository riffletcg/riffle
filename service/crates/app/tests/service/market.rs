//! The market: a product's prices and history from the release being served, each beside
//! whose price it is, the links to them followed, and the alerts a release's prices meet.

use axum::http::StatusCode;
use riffle_service_testing::release::{self, AFFILIATE, PLAIN};
use serde_json::{Value, json};

use crate::harness::{Harness, Person, get, post};
use crate::sync::{change, let_read, push};

/// A service over a database of its own, with every dataset of the first of `versions`
/// versions loaded.
pub async fn loaded(
    name: &str,
    versions: usize,
) -> Option<(Harness, std::sync::Arc<object_store::memory::InMemory>)> {
    let harness = Harness::alone(name).await?;
    let store = release::releases(versions).await;
    harness
        .service
        .load_releases(&*store, Some(&release::version(0)))
        .await
        .expect("the fixture loads");
    Some((harness, store))
}

fn bolt() -> String {
    release::product("m10", "lightning-bolt")
}

async fn read(harness: &Harness, path: &str) -> Value {
    harness
        .send(Person::stranger().anonymous(get(path)))
        .await
        .expect(StatusCode::OK)
        .body
}

#[tokio::test]
async fn a_products_newest_prices_name_their_vendor_and_disclose_an_affiliates_link() {
    let Some((harness, _store)) = loaded("market_prices", 1).await else {
        return;
    };
    let prices = read(
        &harness,
        &format!("/v1/market/games/mtg/products/{}/prices", bolt()),
    )
    .await;
    assert_eq!(prices["release"], release::version(0));
    let by_vendor = |vendor: &str| {
        prices["prices"]
            .as_array()
            .expect("prices")
            .iter()
            .find(|price| price["vendor"] == vendor)
            .cloned()
            .expect("the vendor's price")
    };
    let (affiliate, plain) = (by_vendor(AFFILIATE), by_vendor(PLAIN));
    assert_eq!(affiliate["price"], release::price(AFFILIATE, &bolt(), 0));
    assert_eq!(affiliate["attribution"], "Prices from Card Shop.");
    assert!(
        affiliate["disclosure"]
            .as_str()
            .is_some_and(|said| said.contains("commission"))
    );
    assert_eq!(plain["price"], release::price(PLAIN, &bolt(), 0));
    assert!(
        plain.get("disclosure").is_none(),
        "no disclosure where nothing is earned"
    );

    let follow = |product: &str| {
        Person::stranger().anonymous(post(
            "/v1/market/clicks",
            json!({ "game_id": "mtg", "vendor": AFFILIATE, "product_id": product }),
        ))
    };
    for _ in 0..2 {
        harness
            .send(follow(&bolt()))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    harness
        .send(follow("no-such-product"))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let mut admin = harness.database.admin().await;
    let counted: Vec<(String, i32)> = sqlx::query_as(
        "SELECT product_id, clicks FROM market.price_link_clicks WHERE vendor = $1 AND date = (now() AT TIME ZONE 'UTC')::date",
    )
    .bind(AFFILIATE)
    .fetch_all(&mut admin)
    .await
    .unwrap();
    assert_eq!(
        counted,
        [(bolt(), 2)],
        "a day's clicks are counted, and nothing of who clicked"
    );
}

#[tokio::test]
async fn a_products_history_holds_each_days_price_oldest_first() {
    let Some((harness, store)) = loaded("market_history", 3).await else {
        return;
    };
    harness
        .service
        .load_releases(&*store, Some(&release::version(2)))
        .await
        .expect("the third version loads");
    let path = format!(
        "/v1/market/games/mtg/products/{}/history?vendor={PLAIN}",
        bolt()
    );
    let history = read(&harness, &path).await;
    let points: Vec<(Value, Value)> = history["points"]
        .as_array()
        .expect("points")
        .iter()
        .map(|point| (point["date"].clone(), point["price"].clone()))
        .collect();
    let expected: Vec<(Value, Value)> = (0..=2)
        .map(|day| {
            (
                json!(release::day(day)),
                json!(release::price(PLAIN, &bolt(), day)),
            )
        })
        .collect();
    assert_eq!(points, expected);
}

#[tokio::test]
async fn an_alert_a_release_meets_is_told_once_and_only_where_the_service_may_read_it() {
    let Some((harness, store)) = loaded("market_alerts", 3).await else {
        return;
    };
    let (reader, sealer) = (harness.person().await, harness.person().await);
    let_read(&harness, &reader, "price_alerts").await;
    let below =
        json!({ "game_id": "mtg", "product_id": bolt(), "currency": "USD", "below": "5.00" });
    let answers = push(
        &harness,
        &reader,
        &[change(
            &reader,
            "price_alerts",
            "bolt",
            "create",
            Some(below),
        )],
    )
    .await;
    assert_eq!(answers[0]["kind"], "accepted", "{answers:?}");
    let answers = push(
        &harness,
        &sealer,
        &[change(&sealer, "price_alerts", "bolt", "create", None)],
    )
    .await;
    assert_eq!(answers[0]["kind"], "accepted", "{answers:?}");

    let told = |person: &Person| {
        let call = person.signed(get("/v1/notifications"));
        let harness = &harness;
        async move {
            let notices = harness.send(call).await.expect(StatusCode::OK).body;
            let notices = notices["items"].as_array().cloned().unwrap_or_default();
            notices
                .into_iter()
                .filter(|notice| notice["kind"] == "market.alert_met")
                .collect::<Vec<_>>()
        }
    };
    // Going back to the first day's prices tells nothing new.
    for version in [1, 2, 1] {
        let loaded = harness
            .service
            .load_releases(&*store, Some(&release::version(version)))
            .await;
        assert!(loaded.is_ok(), "version {version} loads: {loaded:?}");
    }
    let notices = told(&reader).await;
    assert_eq!(
        notices.len(),
        2,
        "once for each newer day of prices: {notices:?}"
    );
    assert_eq!(
        notices[0]["payload"]["price"],
        release::price(PLAIN, &bolt(), 2),
        "the cheapest"
    );
    assert!(
        told(&sealer).await.is_empty(),
        "a sealed alert is never read"
    );
}
