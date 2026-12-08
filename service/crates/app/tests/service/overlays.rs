//! Overlays: a page a streamer adds to a broadcast, read with its own token while it is on.

use axum::http::StatusCode;
use riffle_service_flags::Flags;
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
    let source =
        |kind: &str, sources| json!({ "channel": "Stream", "kind": kind, "sources": sources });
    for body in [
        source("binder", json!({ "list_id": "burn" })),
        source("draft", json!({ "table_id": "not-an-id" })),
    ] {
        harness
            .send(owner.signed(post("/v1/overlays/own", body)))
            .await
            .refused(
                StatusCode::UNPROCESSABLE_ENTITY,
                "overlays.overlay_malformed",
            );
    }
    let field_malformed = [
        (
            "channel",
            json!({ "channel": " ", "kind": "list", "sources": { "list_id": "burn" } }),
        ),
        (
            "channel",
            json!({ "channel": "c".repeat(101), "kind": "list", "sources": { "list_id": "burn" } }),
        ),
        (
            "list_id",
            source("list", json!({ "list_id": "b".repeat(201) })),
        ),
        ("list_id", source("list", json!({ "list_id": "two\u{7}" }))),
    ];
    for (field, body) in field_malformed {
        let refused = harness
            .send(owner.signed(post("/v1/overlays/own", body)))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
        assert_eq!(refused.body["params"]["field"], field);
    }
}

#[tokio::test]
async fn an_overlay_is_neither_made_nor_shown_while_public_content_is_off() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = saved(&harness, "private").await;
    let made = harness
        .send(owner.signed(post(
            "/v1/overlays/own",
            json!({ "channel": "Stream", "kind": "list", "sources": { "list_id": "burn" } }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let own = format!(
        "/v1/overlays/own/{}",
        made.body["overlay"]["overlay_id"].as_str().unwrap()
    );
    harness
        .send(owner.signed(put(&own, json!({ "enabled": true }))))
        .await
        .expect(StatusCode::OK);
    drop(harness);

    let Some(off) = Harness::with(|config| config.flags = Flags::on([])).await else {
        return;
    };
    off.send(owner.signed(post(
        "/v1/overlays/own",
        json!({ "channel": "Stream", "kind": "list", "sources": { "list_id": "burn" } }),
    )))
    .await
    .refused(StatusCode::NOT_FOUND, "lists.public_content_off");
    off.send(Person::stranger().anonymous(get(made.body["path"].as_str().unwrap())))
        .await
        .refused(StatusCode::NOT_FOUND, "lists.public_content_off");
    let listed = off
        .send(owner.signed(get("/v1/overlays/own")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        listed.body.as_array().map(Vec::len),
        Some(1),
        "the owner still sees theirs"
    );
    off.send(owner.signed(delete(&own)))
        .await
        .expect(StatusCode::NO_CONTENT);
}
