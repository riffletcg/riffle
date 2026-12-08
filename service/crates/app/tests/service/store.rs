//! The store area: a store's page, shown once moderation passes it; its owner and staff, who
//! alone change it; the stock it publishes and the stores found to have a card; its buylist
//! priced from the market; and its export and erasure.

use axum::http::StatusCode;
use riffle_service_kernel::db;
use riffle_service_testing::release::{self, AFFILIATE};
use serde_json::{Value, json};

use crate::harness::{FLAGGED, HELD_WORD, Harness, Person, delete, get, post, put};
use crate::market::loaded;
use crate::moderation::{decide, queued_where};

fn page(about: &str) -> Value {
    json!({
        "name": "The Shuffle Shop",
        "about": about,
        "city": "Dayton",
        "region": "Ohio",
        "country": "US",
        "latitude": 39.7589,
        "longitude": -84.1916,
        "currency": "USD",
        "buylist_vendor": AFFILIATE,
    })
}

/// Open a store for a new account, and return it with the store's path.
async fn opened(harness: &Harness, about: &str) -> (Person, String, Value) {
    let owner = harness.person().await;
    let store = harness
        .send(owner.signed(post("/v1/store/stores", page(about))))
        .await
        .expect(StatusCode::CREATED)
        .body;
    let path = format!("/v1/store/stores/{}", store["store_id"].as_str().unwrap());
    (owner, path, store)
}

fn line(product: &str, quantity: i32, price: &str) -> Value {
    json!({ "game_id": "mtg", "product_id": product, "finish": "nonfoil", "lang": "en",
            "condition": "near_mint", "quantity": quantity, "price": price })
}

#[tokio::test]
async fn a_store_is_run_by_its_owner_and_staff_and_read_by_anyone() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, path, store) = opened(&harness, "Singles and sealed.").await;
    let (member, other) = (harness.person().await, harness.person().await);
    assert_eq!(store["moderation"], "shown");
    harness
        .send(Person::stranger().anonymous(get(&path)))
        .await
        .expect(StatusCode::OK);
    harness
        .send(owner.signed(post("/v1/store/stores", page(""))))
        .await
        .refused(StatusCode::CONFLICT, "store.already_open");

    let staff = format!("{path}/staff/{}", member.user);
    for person in [&member, &other] {
        harness
            .send(person.signed(put(&path, page("Ours now."))))
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
        harness
            .send(person.signed(put(&staff, json!(null))))
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
    }
    harness
        .send(owner.signed(put(&staff, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let changed = harness
        .send(member.signed(put(&path, page("Open late on Fridays."))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(changed.body["about"], "Open late on Fridays.");
    let managed = harness
        .send(member.signed(get("/v1/store/managed")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(managed.body[0]["store_id"], store["store_id"]);
    for call in [get(&format!("{path}/staff")), delete(&path)] {
        harness
            .send(member.signed(call))
            .await
            .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    }
    let listed = harness
        .send(owner.signed(get(&format!("{path}/staff"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(listed.body[0]["user_id"], json!(member.user));

    harness
        .send(member.signed(delete(&staff)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(member.signed(put(&path, page("Back again."))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(owner.signed(delete(&path)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(Person::stranger().anonymous(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn a_page_out_of_shape_is_refused_and_one_held_is_seen_only_by_who_runs_it() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let mut malformed = page("");
    malformed["country"] = json!("usa");
    harness
        .send(owner.signed(post("/v1/store/stores", malformed)))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "store.page_malformed");

    let (owner, path, store) = opened(&harness, &format!("A {HELD_WORD} store")).await;
    assert_eq!(store["moderation"], "held");
    let stock = format!("{path}/stock");
    harness
        .send(owner.signed(post(
            &stock,
            json!({ "lines": [line("m10-lightning-bolt", 4, "1.25")] }),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    for call in [get(&path), get(&stock), get(&format!("{path}/buylist"))] {
        harness
            .send(Person::stranger().anonymous(call))
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
    }
    let found = harness
        .send(Person::stranger().anonymous(get(
            "/v1/store/stock?game_id=mtg&products=m10-lightning-bolt",
        )))
        .await
        .expect(StatusCode::OK);
    assert!(
        !found.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|found| found["store_id"] == store["store_id"]),
        "a held store is found by no one"
    );
    harness
        .send(owner.signed(get(&path)))
        .await
        .expect(StatusCode::OK);

    let staff = harness.staff().await;
    let entry = queued_where(&harness, &staff, |entry| {
        entry["target_id"] == store["store_id"]
    })
    .await
    .expect("a held page waits in the queue");
    decide(&harness, &staff, &entry, "approve").await;
    let shown = harness
        .send(Person::stranger().anonymous(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(shown.body["moderation"], "shown");
}

#[tokio::test]
async fn published_stock_is_read_by_anyone_and_found_by_the_products_it_holds() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, path, store) = opened(&harness, "").await;
    let member = harness.person().await;
    harness
        .send(owner.signed(put(&format!("{path}/staff/{}", member.user), json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let stock = format!("{path}/stock");
    let product = format!("p-{}", owner.user);
    let publish =
        |person: &Person, lines: Value| person.signed(post(&stock, json!({ "lines": lines })));
    harness
        .send(publish(
            &member,
            json!([
                line(&product, 2, "3.50"),
                line("m10-lightning-bolt", 1, "1.00")
            ]),
        ))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(publish(
            &owner,
            json!([
                line("m10-lightning-bolt", 0, "1.00"),
                line(&product, 3, "3.25")
            ]),
        ))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(publish(
            &harness.person().await,
            json!([line(&product, 9, "0.01")]),
        ))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(publish(&owner, json!([line(&product, -1, "3.25")])))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "store.line_malformed");
    let keyed = |lines: Value| publish(&owner, lines).header("idempotency-key", "stock-1");
    for _ in 0..2 {
        harness
            .send(keyed(json!([line(&product, 3, "3.25")])))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    harness
        .send(keyed(json!([line(&product, 5, "3.25")])))
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "request.idempotency_key_reused",
        );

    let read = harness
        .send(Person::stranger().anonymous(get(&stock)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["items"], json!([line(&product, 3, "3.250000")]));
    let found = harness
        .send(Person::stranger().anonymous(get(&format!(
            "/v1/store/stock?game_id=mtg&products=nothing-here,{product}"
        ))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(found.body["items"][0]["store_id"], store["store_id"]);
    assert_eq!(found.body["items"][0]["latitude"], 39.7589);
    assert_eq!(found.body["items"][0]["lines"][0]["quantity"], 3);
    harness
        .send(Person::stranger().anonymous(get("/v1/store/stock?game_id=mtg&products=,")))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "store.products_malformed");
}

#[tokio::test]
async fn a_buylist_offers_its_share_of_the_vendors_price_from_the_market() {
    let Some((harness, _store)) = loaded("store_buylist", 1).await else {
        return;
    };
    let (owner, path, _store) = opened(&harness, "").await;
    let buylist = format!("{path}/buylist");
    let bolt = release::product("m10", "lightning-bolt");
    let lotus = release::product("lea", "black-lotus");
    let entry = |product: &str, percent: i32| {
        json!({ "game_id": "mtg", "product_id": product, "finish": "nonfoil", "percent": percent,
                "wanted": null })
    };
    let mut wanted = entry(&lotus, 60);
    wanted["wanted"] = json!(2);
    harness
        .send(owner.signed(post(
            &buylist,
            json!({ "entries": [entry(&bolt, 50), wanted, entry("unpriced", 70), entry("gone", 40)] }),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(owner.signed(post(&buylist, json!({ "entries": [entry("gone", 0)] }))))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(owner.signed(post(&buylist, json!({ "entries": [entry(&bolt, 101)] }))))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "store.entry_malformed");

    let read = harness
        .send(Person::stranger().anonymous(get(&buylist)))
        .await
        .expect(StatusCode::OK);
    let offers: Vec<(&str, Value, Value)> = read.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|offer| {
            (
                offer["product_id"].as_str().unwrap(),
                offer["offer"].clone(),
                offer["wanted"].clone(),
            )
        })
        .collect();
    // The vendor sells a bolt for $1.10 and a lotus for $200.10 on the release's first day.
    assert_eq!(release::price(AFFILIATE, &bolt, 0), "1.100000");
    assert_eq!(
        offers,
        [
            (lotus.as_str(), json!("120.06"), json!(2)),
            (bolt.as_str(), json!("0.55"), json!(null)),
            ("unpriced", json!(null), json!(null)),
        ]
    );
}

#[tokio::test]
async fn a_store_is_exported_with_its_owner_and_erased_with_them_and_no_one_else_reaches_it() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, path, store) = opened(&harness, "").await;
    let (member, intruder) = (harness.person().await, harness.person().await);
    let calls = [
        put(&format!("{path}/staff/{}", member.user), json!(null)),
        post(
            &format!("{path}/stock"),
            json!({ "lines": [line("m10-lightning-bolt", 1, "1.00")] }),
        ),
        post(
            &format!("{path}/buylist"),
            json!({ "entries": [{ "game_id": "mtg", "product_id": "m10-lightning-bolt",
                                  "finish": "nonfoil", "percent": 50 }] }),
        ),
    ];
    for call in calls {
        let reply = harness.send(owner.signed(call)).await;
        assert!(reply.status.is_success(), "{}", reply.body);
    }

    let runtime = harness.role(&db::runtime_role("store"));
    let id: uuid::Uuid = store["store_id"].as_str().unwrap().parse().unwrap();
    for (person, statement) in [
        (
            &intruder,
            "UPDATE stores SET name = 'Taken' WHERE store_id = $1",
        ),
        (&intruder, "DELETE FROM stock WHERE store_id = $1"),
        (&member, "DELETE FROM stores WHERE store_id = $1"),
    ] {
        let mut tx = runtime
            .acting(person.user, person.user.into())
            .await
            .unwrap();
        let done = sqlx::query(statement)
            .bind(id)
            .execute(&mut *tx)
            .await
            .unwrap();
        assert_eq!(done.rows_affected(), 0, "{statement}");
    }

    let export = |person: &Person| person.signed(post("/v1/accounts/export", json!(null)));
    let exported = harness.send(export(&owner)).await.expect(StatusCode::OK);
    let own = &exported.body["areas"]["store"]["stores"][0];
    assert_eq!(own["store_id"], store["store_id"]);
    assert_eq!(own["staff"][0]["user_id"], json!(member.user));
    assert_eq!(own["stock"][0]["quantity"], 1);
    assert_eq!(own["buylist"][0]["percent"], 50);
    let exported = harness.send(export(&member)).await.expect(StatusCode::OK);
    assert_eq!(
        exported.body["areas"]["store"]["staff_of"][0]["store_id"],
        store["store_id"]
    );

    harness
        .service
        .accounts
        .erase_account(owner.user)
        .await
        .expect("the account is erased");
    let mut admin = harness.database.admin().await;
    let left: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM store.stores WHERE store_id = $1) \
              + (SELECT count(*) FROM store.staff WHERE store_id = $1) \
              + (SELECT count(*) FROM store.stock WHERE store_id = $1) \
              + (SELECT count(*) FROM store.buylist WHERE store_id = $1)",
    )
    .bind(id)
    .fetch_one(&mut admin)
    .await
    .unwrap();
    assert_eq!(left, 0, "the store went with its owner");
}

#[tokio::test]
async fn a_member_of_staff_erased_leaves_the_store_and_a_flagged_page_is_held() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, path, _store) = opened(&harness, "").await;
    let member = harness.person().await;
    harness
        .send(owner.signed(put(&format!("{path}/staff/{}", member.user), json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .service
        .accounts
        .erase_account(member.user)
        .await
        .expect("the account is erased");
    let listed = harness
        .send(owner.signed(get(&format!("{path}/staff"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(listed.body, json!([]));

    let flagged = harness
        .send(owner.signed(put(&path, page(&format!("Odd {FLAGGED}")))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(flagged.body["moderation"], "held");
}

/// Seal a store's key for the members named, as its owner's device does.
fn sealed_for(path: &str, key_id: &str, members: &[&Person]) -> crate::harness::Call {
    let copies: Vec<Value> = members
        .iter()
        .map(|member| json!({ "user_id": member.user, "sealed": format!("{key_id} for {}", member.user.0) }))
        .collect();
    put(
        &format!("{path}/keys"),
        json!({ "key_id": key_id, "members": copies }),
    )
}

#[tokio::test]
async fn a_stores_key_is_sealed_for_each_member_and_due_again_when_one_leaves() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, path, _) = opened(&harness, "Singles.").await;
    let (first, second, other) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    for member in [&first, &second] {
        harness
            .send(owner.signed(put(&format!("{path}/staff/{}", member.user), json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    for members in [vec![&first], vec![&first, &second, &other]] {
        harness
            .send(owner.signed(sealed_for(&path, "k1", &members)))
            .await
            .refused(
                StatusCode::UNPROCESSABLE_ENTITY,
                "store.key_copies_mismatched",
            );
    }
    harness
        .send(first.signed(sealed_for(&path, "k1", &[&first, &second])))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    harness
        .send(owner.signed(sealed_for(&path, "k1", &[&first, &second])))
        .await
        .expect(StatusCode::NO_CONTENT);

    let keys = format!("{path}/keys");
    let all = harness
        .send(owner.signed(get(&keys)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (
            all.body["rekey_due"].clone(),
            all.body["keys"].as_array().unwrap().len()
        ),
        (json!(false), 2)
    );
    let own = harness
        .send(first.signed(get(&keys)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        own.body["keys"],
        json!([{ "user_id": first.user, "key_id": "k1", "sealed": format!("k1 for {}", first.user.0) }]),
        "a member reads their own copy alone"
    );
    harness
        .send(other.signed(get(&keys)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");

    harness
        .send(second.signed(delete(&format!("{path}/staff/{}", second.user))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let after = harness
        .send(owner.signed(get(&keys)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(after.body["rekey_due"], true);
    assert_eq!(after.body["keys"][0]["user_id"], json!(first.user));
    assert_eq!(after.body["keys"].as_array().unwrap().len(), 1);
    let staff = harness
        .send(owner.signed(get(&format!("{path}/staff"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(staff.body[0]["key_ids"], json!(["k1"]));
    harness
        .send(owner.signed(sealed_for(&path, "k2", &[&first])))
        .await
        .expect(StatusCode::NO_CONTENT);
    let rekeyed = harness
        .send(owner.signed(get(&keys)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(rekeyed.body["rekey_due"], false);
}

#[tokio::test]
async fn a_member_of_staff_syncs_the_stores_space_once_it_is_a_business_space() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, path, store) = opened(&harness, "Singles.").await;
    let member = harness.person().await;
    let staff = format!("{path}/staff/{}", member.user);
    harness
        .send(owner.signed(put(&staff, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let changes = format!(
        "/v1/sync/{}/changes?after=0",
        store["store_id"].as_str().unwrap()
    );
    harness
        .send(member.signed(get(&changes)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let business = json!({ "kind": "business", "home_currency": "USD" });
    harness
        .send(owner.signed(put("/v1/accounts/space", business)))
        .await
        .expect(StatusCode::OK);
    harness
        .send(member.signed(get(&changes)))
        .await
        .expect(StatusCode::OK);
    harness
        .send(owner.signed(delete(&staff)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(member.signed(get(&changes)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}
