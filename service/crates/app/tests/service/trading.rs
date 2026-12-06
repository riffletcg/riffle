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
        listed.body,
        json!([]),
        "a held trade is its proposer's alone"
    );

    let mut malformed = offer(&counterparty, "");
    malformed["lines"][0]["cash_amount"] = json!("1.00");
    harness
        .send(proposer.signed(post("/v1/trading/trades", malformed)))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "trading.line_malformed");
}
