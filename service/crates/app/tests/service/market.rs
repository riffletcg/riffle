//! The market: a product's prices and history from the release being served, each beside
//! whose price it is, the links to them followed, and the alerts a release's prices meet.

use axum::http::StatusCode;
use riffle_service_market::SellPrice;
use riffle_service_testing::release::{self, AFFILIATE, PLAIN};
use serde_json::{Value, json};

use crate::harness::{Harness, Person, delete, get, post};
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
        .load_releases(&release::bucket(&store), Some(&release::version(0)))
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
async fn a_products_history_holds_each_days_price_by_kind_oldest_first() {
    let Some((harness, store)) = loaded("market_history", 3).await else {
        return;
    };
    harness
        .service
        .load_releases(&release::bucket(&store), Some(&release::version(2)))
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
    assert!(
        history["points"]
            .as_array()
            .expect("points")
            .iter()
            .all(|point| point["kind"] == "sell" && point["condition"].is_string()),
        "each day says what kind of price it is and in what condition"
    );
    let offers = read(&harness, &format!("{path}&kind=buy")).await;
    assert_eq!(
        offers["points"],
        json!([]),
        "only the kind asked for is given"
    );
}

#[tokio::test]
async fn several_products_histories_come_in_one_answer_in_the_order_named_and_from_a_day() {
    let Some((harness, store)) = loaded("market_histories", 2).await else {
        return;
    };
    harness
        .service
        .load_releases(&release::bucket(&store), Some(&release::version(1)))
        .await
        .expect("the second version loads");
    let lotus = release::product("lea", "black-lotus");
    let path = format!(
        "/v1/market/games/mtg/histories?products={},{lotus},no-such-product,{}&vendor={PLAIN}",
        bolt(),
        bolt()
    );
    let answer = read(&harness, &path).await;
    assert_eq!(answer["release"], release::version(1));
    let prices_of = |product: &str| -> Vec<Value> {
        (0..=1)
            .map(|day| json!([release::day(day), release::price(PLAIN, product, day)]))
            .collect()
    };
    let histories: Vec<(Value, Vec<Value>)> = answer["histories"]
        .as_array()
        .expect("histories")
        .iter()
        .map(|history| {
            let points = history["points"]
                .as_array()
                .expect("points")
                .iter()
                .map(|point| json!([point["date"], point["price"]]))
                .collect();
            (history["product_id"].clone(), points)
        })
        .collect();
    assert_eq!(
        histories,
        [
            (json!(bolt()), prices_of(&bolt())),
            (json!(lotus), prices_of(&lotus)),
            (json!("no-such-product"), Vec::new()),
        ],
        "each product once, in the order named, with only the vendor asked for"
    );

    let since = read(
        &harness,
        &format!(
            "/v1/market/games/mtg/histories?products={lotus}&vendor={PLAIN}&since={}",
            release::day(1)
        ),
    )
    .await;
    let dates: Vec<&Value> = since["histories"][0]["points"]
        .as_array()
        .expect("points")
        .iter()
        .map(|point| &point["date"])
        .collect();
    assert_eq!(
        dates,
        [&json!(release::day(1))],
        "only the days from since on"
    );
    harness
        .send(Person::stranger().anonymous(get(&format!(
            "/v1/market/games/mtg/histories?products={lotus}&since=yesterday"
        ))))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");

    let too_many: Vec<String> = (0..=100).map(|n| format!("p{n}")).collect();
    for products in [too_many.join(","), format!("{},", bolt())] {
        harness
            .send(Person::stranger().anonymous(get(&format!(
                "/v1/market/games/mtg/histories?products={products}"
            ))))
            .await
            .refused(
                StatusCode::UNPROCESSABLE_ENTITY,
                "market.products_malformed",
            );
    }
}

#[tokio::test]
async fn an_alert_a_release_meets_is_told_once_and_only_where_the_service_may_read_it() {
    let Some((harness, store)) = loaded("market_alerts", 3).await else {
        return;
    };
    let (reader, sealer) = (harness.person().await, harness.person().await);
    wait_for_bolt(&harness, &reader).await;
    let answers = push(
        &harness,
        &sealer,
        &[change(&sealer, "price_alerts", "bolt", "create", None)],
    )
    .await;
    assert_eq!(answers[0]["kind"], "accepted", "{answers:?}");

    // Going back to the first day's prices tells nothing new.
    for version in [1, 2, 1] {
        let loaded = harness
            .service
            .load_releases(&release::bucket(&store), Some(&release::version(version)))
            .await;
        assert!(loaded.is_ok(), "version {version} loads: {loaded:?}");
    }
    harness.deliver().await;
    let notices = told(&harness, &reader).await;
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
        told(&harness, &sealer).await.is_empty(),
        "a sealed alert is never read"
    );
}

/// Let the service read a person's alerts, and wait for the price of a Lightning Bolt to
/// fall below five dollars.
async fn wait_for_bolt(harness: &Harness, person: &Person) {
    let_read(harness, person, "price_alerts").await;
    let below =
        json!({ "game_id": "mtg", "product_id": bolt(), "currency": "USD", "below": "5.00" });
    let alert = change(person, "price_alerts", "bolt", "create", Some(below));
    let answers = push(harness, person, &[alert]).await;
    assert_eq!(answers[0]["kind"], "accepted", "{answers:?}");
}

/// The notices of met alerts a person was told of.
async fn told(harness: &Harness, person: &Person) -> Vec<Value> {
    let notices = harness
        .send(person.signed(get("/v1/notifications")))
        .await
        .expect(StatusCode::OK)
        .body;
    let notices = notices["items"].as_array().cloned().unwrap_or_default();
    notices
        .into_iter()
        .filter(|notice| notice["kind"] == "market.alert_met")
        .collect()
}

#[tokio::test]
async fn an_alert_whose_owner_took_back_their_consent_is_not_told_though_it_is_still_kept() {
    let Some((harness, store)) = loaded("market_alerts_revoked", 2).await else {
        return;
    };
    let reader = harness.person().await;
    wait_for_bolt(&harness, &reader).await;
    harness
        .send(reader.signed(delete("/v1/accounts/consents/server_readable:price_alerts")))
        .await
        .expect(StatusCode::NO_CONTENT);
    // The plain copy is erased only when the relay hands on the consent taken back; a release
    // loaded before then must not tell the alert.
    let mut admin = harness.database.admin().await;
    let kept: i64 =
        sqlx::query_scalar("SELECT count(*) FROM market.price_alerts WHERE key_id IS NULL")
            .fetch_one(&mut admin)
            .await
            .unwrap();
    assert_eq!(kept, 1);
    harness
        .service
        .load_releases(&release::bucket(&store), Some(&release::version(1)))
        .await
        .expect("the next version loads");
    harness.deliver().await;
    assert!(told(&harness, &reader).await.is_empty());
}

#[tokio::test]
async fn a_products_sell_price_at_a_vendor_is_read_by_finish_and_currency() {
    let Some((harness, _store)) = loaded("market_sell_prices", 1).await else {
        return;
    };
    let market = &harness.service.market;
    let sought = [bolt(), "unpriced".to_owned()];
    let prices = market
        .sell_prices("mtg", AFFILIATE, "USD", &sought)
        .await
        .expect("prices are read");
    assert_eq!(
        prices,
        [SellPrice {
            product_id: bolt(),
            finish: "nonfoil".to_owned(),
            price: release::price(AFFILIATE, &bolt(), 0),
        }]
    );
    let in_euros = market
        .sell_prices("mtg", AFFILIATE, "EUR", &sought)
        .await
        .expect("prices are read");
    assert!(in_euros.is_empty(), "the vendor prices nothing in euros");
}
