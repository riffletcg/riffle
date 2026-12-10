//! Models: words turned into a search the core checks, told only the asker's own lists, and
//! those only once they agreed to it.

use axum::http::StatusCode;
use riffle_service_models::LISTS_FOR_MODELS;
use serde_json::{Value, json};

use crate::harness::{Harness, Person, get, post};
use crate::lists::saved;
use crate::sync::let_read;

#[tokio::test]
async fn a_proposal_is_checked_by_the_core_and_given_only_the_askers_own_lists() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let asker = saved(&harness, "private").await;
    saved(&harness, "public").await;
    let ask = |words: &str, with_my_lists: bool| {
        asker.signed(post(
            "/v1/models/proposals",
            json!({ "game": "mtg", "words": words, "with_my_lists": with_my_lists }),
        ))
    };
    let refused = harness
        .send(ask("t:creature c:r", true))
        .await
        .refused(StatusCode::FORBIDDEN, "models.consent_required");
    assert_eq!(
        refused.body["params"]["purpose"],
        format!("server_readable:{LISTS_FOR_MODELS}")
    );
    assert!(
        harness.model.given.lock().unwrap().is_empty(),
        "nothing reaches the model without the consent"
    );
    let_read(&harness, &asker, LISTS_FOR_MODELS).await;
    let read = harness
        .send(ask("t:creature c:r", true))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["expression"], "t:creature c:r");
    assert_eq!(read.body["problems"], json!([]));
    assert_eq!(
        harness.model.given.lock().unwrap().last().cloned(),
        Some(vec!["Burn".to_owned()]),
        "the model reads the asker's one list, not anyone else's"
    );
    let unread = harness.send(ask("t:", false)).await.expect(StatusCode::OK);
    assert!(
        unread.body["problems"]
            .as_array()
            .is_some_and(|problems| !problems.is_empty()),
        "{}",
        unread.body
    );
    assert_eq!(
        harness.model.given.lock().unwrap().last().cloned(),
        Some(Vec::new())
    );
    harness
        .send(ask("  ", false))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
    harness
        .send(Person::stranger().anonymous(post(
            "/v1/models/proposals",
            json!({ "game": "mtg", "words": "red" }),
        )))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

/// Ask the service its model provider, and to let it read one's lists for models.
async fn provider_and_consent(harness: &Harness) -> (Value, crate::harness::Reply) {
    let read = harness
        .send(Person::stranger().anonymous(get("/v1/models/provider")))
        .await
        .expect(StatusCode::OK);
    let person = harness.person().await;
    let purpose = format!("server_readable:{LISTS_FOR_MODELS}");
    let consent = json!({ "purpose": purpose, "text_version": "2026-12" });
    let agreed = harness
        .send(person.signed(post("/v1/accounts/consents", consent)))
        .await;
    (read.body["provider"].clone(), agreed)
}

#[tokio::test]
async fn the_provider_is_named_and_with_none_no_one_lets_it_read_their_lists() {
    // One service at a time, as each holds one of the few slots tests share.
    if let Some(harness) = Harness::start().await {
        let (provider, agreed) = provider_and_consent(&harness).await;
        assert_eq!(provider, "Parrot Models");
        agreed.expect(StatusCode::OK);
    }
    if let Some(harness) = Harness::without_model().await {
        let (provider, agreed) = provider_and_consent(&harness).await;
        assert_eq!(provider, Value::Null);
        agreed.refused(
            StatusCode::SERVICE_UNAVAILABLE,
            "accounts.purpose_unavailable",
        );
    }
}
