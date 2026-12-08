//! The collection: readable lots counted by their books, a transaction kept only when the
//! core's ledger check passes, imports synced as versioned rows, and an imported file's rows
//! matched against the release.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::catalog::loaded;
use crate::harness::{Harness, Person, get, post};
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

    let other = harness.person().await;
    let_read(&harness, &other, "holdings").await;
    let theirs = harness
        .send(other.signed(get("/v1/collection/holdings")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        theirs.body["items"],
        json!([]),
        "a lot is its owner's alone"
    );
    harness
        .send(Person::stranger().anonymous(get("/v1/collection/holdings")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn a_readable_transaction_is_kept_with_its_money_only_when_the_cores_ledger_check_passes() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let_read(&harness, &owner, "ledger_transactions").await;
    let bought = |paid: Value| {
        json!({ "kind": "acquire", "date": "2026-12-02", "inferred": true, "entries": [
            { "holding_id": "lot-1", "qty": 2, "amount": "3.5", "currency": "EUR", "basis_home": "3.8",
              "home_currency": "USD", "rate": "1.08571429", "rate_source": "ecb", "rate_date": "2026-12-01" },
            paid,
        ] })
    };
    let changes = [
        (
            "t-1",
            bought(json!({ "account_id": "cash", "amount": "-3", "currency": "EUR" })),
        ),
        ("t-2", bought(json!({ "account_id": "cash" }))),
        (
            "t-3",
            bought(json!({ "account_id": "cash", "amount": -3.5, "currency": "EUR" })),
        ),
        (
            "t-4",
            bought(json!({ "account_id": "cash", "amount": "-3.5", "currency": "EUR" })),
        ),
    ]
    .map(|(row_id, fields)| {
        change(
            &owner,
            "ledger_transactions",
            row_id,
            "acquire",
            Some(fields),
        )
    });
    let answers = push(&harness, &owner, &changes).await;
    let codes: Vec<&Value> = answers.iter().map(|answer| &answer["code"]).collect();
    assert_eq!(
        codes,
        [
            &json!("ledger.unbalanced"),
            &json!("ledger.money_partial"),
            &json!("sync.row_malformed"),
            &Value::Null
        ],
        "{answers:?}"
    );
    assert_eq!(answers[3]["kind"], "accepted", "{answers:?}");

    let export = harness
        .send(owner.signed(post("/v1/accounts/export", json!(null))))
        .await
        .expect(StatusCode::OK);
    let kept = &export.body["areas"]["collection"]["ledger_transactions"];
    assert_eq!(kept.as_array().map(Vec::len), Some(1), "{kept}");
    assert_eq!(
        kept[0]["inferred"], true,
        "an inferred transaction is kept as one"
    );
    let line = &kept[0]["entries"][0];
    let money = ["amount", "basis_home", "home_currency", "rate", "rate_date"]
        .map(|field| line[field].clone());
    assert_eq!(
        money,
        [
            json!(3.5),
            json!(3.8),
            json!("USD"),
            json!(1.08571429),
            json!("2026-12-01")
        ]
    );
}

#[tokio::test]
async fn an_import_and_its_rows_sync_as_versioned_rows_in_the_cores_shape() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    for entity in ["imports", "import_rows"] {
        let_read(&harness, &owner, entity).await;
    }
    let import = json!({ "game": "mtg", "layout": "manabox", "file_name": "cards.csv", "sha256": "ab".repeat(32),
        "bytes": 120, "imported_at": "2026-12-07T09:30:00.000-05:00", "release": "2026-12-01" });
    let row = |status: &str| {
        json!({ "import_id": "import-1", "row": 2, "status": status,
            "raw": { "line": 2, "quantity": 4, "holding": { "name": "Lightning Bolt" } },
            "item_id": "lightning-bolt", "product_id": "m10-lightning-bolt", "method": "name", "transaction_id": "t-1" })
    };
    let mut undone_import = import.clone();
    undone_import["undone_at"] = json!("2026-12-08T10:00:00.000-05:00");
    let mut undone = change(
        &owner,
        "imports",
        "import-1",
        "set_fields",
        Some(undone_import),
    );
    undone["base_version"] = json!(1);
    let answers = push(
        &harness,
        &owner,
        &[
            change(&owner, "imports", "import-1", "create", Some(import)),
            change(
                &owner,
                "import_rows",
                "row-2",
                "create",
                Some(row("matched")),
            ),
            change(&owner, "import_rows", "row-3", "create", Some(row("found"))),
            undone,
        ],
    )
    .await;
    let kinds: Vec<&Value> = answers.iter().map(|answer| &answer["kind"]).collect();
    assert_eq!(
        kinds,
        [
            &json!("accepted"),
            &json!("accepted"),
            &json!("refused"),
            &json!("accepted")
        ],
        "{answers:?}"
    );
    assert_eq!(answers[2]["code"], "sync.row_malformed");
    assert_eq!(answers[3]["version"], 2);

    let export = harness
        .send(owner.signed(post("/v1/accounts/export", json!(null))))
        .await
        .expect(StatusCode::OK);
    let kept = &export.body["areas"]["collection"];
    assert_eq!(kept["imports"][0]["layout"], "manabox");
    assert!(kept["imports"][0]["undone_at"].is_string(), "{kept}");
    assert_eq!(kept["import_rows"][0]["status"], "matched");
    assert_eq!(kept["import_rows"][0]["raw"]["quantity"], 4);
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
        { "name": "Lightning Bolt", "quantity": 4 },
        { "name": "Black Lotus", "quantity": 2 },
    ] });
    let report = harness
        .send(owner.signed(post("/v1/collection/imports", file)))
        .await
        .expect(StatusCode::OK);
    let counts = ["matched", "ambiguous", "unmatched"].map(|kind| report.body[kind].clone());
    assert_eq!(counts, [json!(3), json!(0), json!(1)]);
    let rows = &report.body["rows"];
    assert_eq!(rows[0]["item_ids"], json!(["black-lotus"]));
    assert_eq!(rows[1]["match"], "unmatched");
    assert_eq!(rows[2]["item_ids"], json!(["lightning-bolt"]));
    assert_eq!(
        rows[3]["item_ids"],
        json!(["black-lotus"]),
        "a name met twice"
    );
}

#[tokio::test]
async fn an_import_is_matched_only_for_someone_signed_in_and_within_its_limits() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let file = |name: String| json!({ "game": "mtg", "rows": [{ "name": name, "quantity": 1 }] });
    harness
        .send(Person::stranger().anonymous(post(
            "/v1/collection/imports",
            file("Black Lotus".to_owned()),
        )))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    let owner = harness.person().await;
    harness
        .send(owner.signed(post("/v1/collection/imports", file("x".repeat(201)))))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
}
