//! Trading: a trade offered to someone in a group with the proposer, seen by its two sides,
//! and answered once.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::harness::{HELD_WORD, Harness, Person, get, post, put};
use crate::moderation::notices;
use crate::social::group_of;

fn offer(counterparty: &Person, note: &str) -> Value {
    json!({
        "counterparty_id": counterparty.user,
        "note": note,
        "lines": [
            { "side": "proposer", "product_id": "m10-lightning-bolt", "qty": 2, "condition": "near_mint" },
            { "side": "counterparty", "cash_amount": "5.50", "currency": "USD" },
        ],
    })
}

async fn kinds(harness: &Harness, person: &Person) -> Vec<Value> {
    notices(harness, person)
        .await
        .iter()
        .map(|notice| notice["kind"].clone())
        .collect()
}

#[tokio::test]
async fn a_trade_is_offered_in_a_group_seen_by_both_sides_and_answered_once() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (proposer, counterparty, outsider) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    harness
        .send(proposer.signed(post(
            "/v1/trading/trades",
            offer(&counterparty, "Bolts for cash?"),
        )))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    group_of(&harness, &proposer, &[&counterparty]).await;
    let made = harness
        .send(proposer.signed(post(
            "/v1/trading/trades",
            offer(&counterparty, "Bolts for cash?"),
        )))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(made.body["lines"][1]["cash_amount"], "5.500000");
    assert!(
        kinds(&harness, &counterparty)
            .await
            .contains(&json!("trading.offered"))
    );
    let path = format!(
        "/v1/trading/trades/{}",
        made.body["trade_id"].as_str().unwrap()
    );
    harness
        .send(counterparty.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    harness
        .send(outsider.signed(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");

    let state = format!("{path}/state");
    harness
        .send(proposer.signed(put(&state, json!({ "state": "accepted" }))))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "trading.answer_unknown");
    let accepted = harness
        .send(counterparty.signed(put(&state, json!({ "state": "accepted" }))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(accepted.body["state"], "accepted");
    assert!(
        kinds(&harness, &proposer)
            .await
            .contains(&json!("trading.answered"))
    );
    harness
        .send(proposer.signed(put(&state, json!({ "state": "withdrawn" }))))
        .await
        .refused(StatusCode::CONFLICT, "trading.answered");
}

#[tokio::test]
async fn a_trade_with_a_held_note_waits_and_a_malformed_line_is_refused() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (proposer, counterparty) = (harness.person().await, harness.person().await);
    group_of(&harness, &proposer, &[&counterparty]).await;
    let held = harness
        .send(proposer.signed(post(
            "/v1/trading/trades",
            offer(&counterparty, &format!("A {HELD_WORD} offer")),
        )))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(held.body["moderation"], "held");
    let listed = harness
        .send(counterparty.signed(get("/v1/trading/trades")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        listed.body["items"],
        json!([]),
        "a held trade is its proposer's alone"
    );
    assert!(
        !kinds(&harness, &counterparty)
            .await
            .contains(&json!("trading.offered")),
        "nobody is told of a held trade"
    );

    let mut malformed = offer(&counterparty, "");
    malformed["lines"][0]["cash_amount"] = json!("1.00");
    harness
        .send(proposer.signed(post("/v1/trading/trades", malformed)))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "trading.line_malformed");
    for (field, value) in [
        ("cash_amount", json!("-1")),
        ("cash_amount", json!("1.1234567")),
        ("currency", json!("usd")),
    ] {
        let mut malformed = offer(&counterparty, "");
        malformed["lines"][1][field] = value;
        let refused = harness
            .send(proposer.signed(post("/v1/trading/trades", malformed)))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "trading.line_malformed");
        assert_eq!(refused.body["params"]["line"], 1, "{field}");
    }
    let long_note = offer(&counterparty, &"x".repeat(2001));
    harness
        .send(proposer.signed(post("/v1/trading/trades", long_note)))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
}

#[tokio::test]
async fn trades_are_listed_a_page_at_a_time_and_an_offer_sent_again_with_its_key_is_made_once() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (proposer, counterparty) = (harness.person().await, harness.person().await);
    group_of(&harness, &proposer, &[&counterparty]).await;
    let keyed = |key: &str| {
        let call =
            post("/v1/trading/trades", offer(&counterparty, "")).header("idempotency-key", key);
        harness.send(proposer.signed(call))
    };
    let first = keyed("offer-1").await.expect(StatusCode::CREATED);
    let again = keyed("offer-1").await.expect(StatusCode::CREATED);
    assert_eq!(first.body["trade_id"], again.body["trade_id"]);
    let second = keyed("offer-2").await.expect(StatusCode::CREATED);

    let page = harness
        .send(counterparty.signed(get("/v1/trading/trades?page_size=1")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        page.body["items"][0]["trade_id"], second.body["trade_id"],
        "newest first"
    );
    let token = page.body["next_page_token"].as_str().unwrap();
    let next = harness
        .send(counterparty.signed(get(&format!(
            "/v1/trading/trades?page_size=1&page_token={token}"
        ))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(next.body["items"][0]["trade_id"], first.body["trade_id"]);
    assert!(
        next.body.get("next_page_token").is_none(),
        "two trades, not three"
    );
}

#[tokio::test]
async fn every_trading_route_is_refused_signed_out_and_finds_nothing_for_another_account() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (proposer, counterparty, outsider) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    group_of(&harness, &proposer, &[&counterparty]).await;
    let made = harness
        .send(proposer.signed(post("/v1/trading/trades", offer(&counterparty, ""))))
        .await
        .expect(StatusCode::CREATED);
    let path = format!(
        "/v1/trading/trades/{}",
        made.body["trade_id"].as_str().unwrap()
    );
    let state = format!("{path}/state");
    for route in [
        get("/v1/trading/trades"),
        post("/v1/trading/trades", offer(&counterparty, "")),
        get(&path),
        put(&state, json!({ "state": "declined" })),
    ] {
        harness
            .send(outsider.anonymous(route))
            .await
            .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    }
    for route in [get(&path), put(&state, json!({ "state": "declined" }))] {
        harness
            .send(outsider.signed(route))
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
    }
    harness
        .send(outsider.signed(post("/v1/trading/trades", offer(&counterparty, ""))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let listed = harness
        .send(outsider.signed(get("/v1/trading/trades")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(listed.body["items"], json!([]));
}
