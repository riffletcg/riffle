//! Overlays: a page a streamer adds to a broadcast, read with its own token while it is on.

use axum::http::StatusCode;
use serde_json::json;

use crate::harness::{Harness, Person, delete, get, post, put};
use crate::lists::saved;

#[tokio::test]
async fn an_overlay_shows_its_owners_list_while_it_is_on_and_until_it_is_deleted() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = saved(&harness, "private").await;
    let made = harness
        .send(owner.signed(post(
            "/v1/overlays/own",
            json!({ "channel": "Friday stream", "kind": "list", "sources": { "list_id": "burn" } }),
        )))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(made.body["overlay"]["enabled"], false);
    let live = made.body["path"].as_str().unwrap().to_owned();
    assert!(made.body["token"].as_str().unwrap().starts_with("rfo"));
    let viewer = Person::stranger();
    harness
        .send(viewer.anonymous(get(&live)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");

    let own = format!(
        "/v1/overlays/own/{}",
        made.body["overlay"]["overlay_id"].as_str().unwrap()
    );
    harness
        .send(owner.signed(put(&own, json!({ "enabled": true }))))
        .await
        .expect(StatusCode::OK);
    let shown = harness
        .send(viewer.anonymous(get(&live)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (
            shown.body["kind"].as_str(),
            shown.body["list"]["name"].as_str()
        ),
        (Some("list"), Some("Burn"))
    );

    let other = harness.person().await;
    harness
        .send(other.signed(put(&own, json!({ "enabled": false }))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let listed = harness
        .send(owner.signed(get("/v1/overlays/own")))
        .await
        .expect(StatusCode::OK);
    assert!(
        listed.body[0].get("token").is_none(),
        "a token is shown once"
    );
    harness
        .send(owner.signed(delete(&own)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(viewer.anonymous(get(&live)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn an_overlay_is_refused_a_source_it_cannot_show() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    for body in [
        json!({ "channel": "Stream", "kind": "binder", "sources": { "list_id": "burn" } }),
        json!({ "channel": "Stream", "kind": "draft", "sources": { "table_id": "not-an-id" } }),
        json!({ "channel": " ", "kind": "list", "sources": { "list_id": "burn" } }),
    ] {
        harness
            .send(owner.signed(post("/v1/overlays/own", body)))
            .await
            .refused(
                StatusCode::UNPROCESSABLE_ENTITY,
                "overlays.overlay_malformed",
            );
    }
}
