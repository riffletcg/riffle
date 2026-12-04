//! The collection: readable lots counted by their books, a transaction that must balance,
//! and an imported file's rows matched against the release.

use axum::http::StatusCode;
use serde_json::json;

use crate::catalog::loaded;
use crate::harness::{Harness, get, post};
use crate::sync::{change, let_read, push};

#[tokio::test]
async fn a_lot_holds_as_many_copies_as_its_transactions_add_up_to() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    for entity in ["holdings", "ledger_transactions"] {
        let_read(&harness, &owner, entity).await;
    }
    let lot = json!({ "product_id": "m10-lightning-bolt", "market": "paper", "proxy": false, "source": "hand",
        "created_at": "2026-12-02T10:00:00Z" });
    let bought = json!({ "kind": "acquire", "date": "2026-12-02", "entries": [{ "holding_id": "lot-1", "qty": 4 }] });
    let sold = json!({ "kind": "dispose", "date": "2026-12-03", "entries": [{ "holding_id": "lot-1", "qty": -1 }] });
    let answers = push(
        &harness,
        &owner,
        &[
            change(&owner, "holdings", "lot-1", "create", Some(lot)),
            change(
                &owner,
                "ledger_transactions",
                "t-1",
                "acquire",
                Some(bought),
            ),
            change(&owner, "ledger_transactions", "t-2", "dispose", Some(sold)),
        ],
    )
    .await;
    assert!(
        answers.iter().all(|answer| answer["kind"] == "accepted"),
        "{answers:?}"
    );
    let held = harness
        .send(owner.signed(get("/v1/collection/holdings")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(held.body["items"][0]["holding_id"], "lot-1");
    assert_eq!(held.body["items"][0]["quantity"], 3);
}

#[tokio::test]
async fn a_transaction_whose_lines_all_name_an_account_must_balance_in_copies() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let_read(&harness, &owner, "ledger_transactions").await;
    let lines = |given: i64| {
        json!({ "kind": "trade", "entries": [
            { "account_id": "inventory", "currency": "USD", "holding_id": "lot-1", "qty": 2 },
            { "account_id": "counterparty", "currency": "USD", "holding_id": "lot-1", "qty": -given },
        ] })
    };
    let answers = push(
        &harness,
        &owner,
        &[
            change(
                &owner,
                "ledger_transactions",
                "t-1",
                "trade",
                Some(lines(1)),
            ),
            change(
                &owner,
                "ledger_transactions",
                "t-2",
                "trade",
                Some(lines(2)),
            ),
        ],
    )
    .await;
    assert_eq!(answers[0]["code"], "collection.unbalanced", "{answers:?}");
    assert_eq!(answers[1]["kind"], "accepted", "{answers:?}");
}

#[tokio::test]
async fn an_imported_files_rows_are_matched_against_the_release_by_name() {
    let Some((harness, _store)) = loaded("collection_imports", 1).await else {
        return;
    };
    let owner = harness.person().await;
    let file = json!({ "game": "mtg", "rows": [
        { "name": "black lotus", "quantity": 1 },
        { "name": "No Such Card", "quantity": 3 },
    ] });
    let report = harness
        .send(owner.signed(post("/v1/collection/imports", file)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (
            report.body["matched"].clone(),
            report.body["unmatched"].clone()
        ),
        (json!(1), json!(1))
    );
    assert_eq!(report.body["rows"][0]["item_ids"], json!(["black-lotus"]));
    assert_eq!(report.body["rows"][1]["match"], "unmatched");
}
