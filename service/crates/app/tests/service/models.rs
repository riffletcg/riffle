//! Models: words turned into a search the core checks, told only the asker's own lists.

use axum::http::StatusCode;
use serde_json::json;

use crate::harness::{Harness, Person, post};
use crate::lists::saved;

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
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "models.words_invalid");
    harness
        .send(Person::stranger().anonymous(post(
            "/v1/models/proposals",
            json!({ "game": "mtg", "words": "red" }),
        )))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}
