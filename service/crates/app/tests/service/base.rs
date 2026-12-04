//! What every route shares: the checks a request passes before its area sees it, the
//! problem documents refusals are written as, the area budgets, and the description.

use std::collections::BTreeMap;

use axum::http::{StatusCode, header};
use riffle_service_limits::Limit;
use riffle_service_testing::service_root;
use serde_json::json;

use crate::harness::{Harness, Person, delete, get, post};

#[tokio::test]
async fn the_health_route_answers_whoever_asks() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let reply = harness.send(get("/v1/health")).await.expect(StatusCode::OK);
    assert_eq!(reply.body, json!({ "status": "ok" }));
}

#[tokio::test]
async fn a_request_that_does_not_name_its_client_is_refused_by_the_header_it_lacks() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    for missing in ["user-agent", "accept"] {
        let reply = harness.send(get("/v1/health").without(missing)).await;
        let reply = reply.refused(StatusCode::BAD_REQUEST, "request.headers_required");
        assert_eq!(reply.body["params"]["header"], missing);
    }
}

#[tokio::test]
async fn a_refusal_is_a_problem_document_with_a_stable_code() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let reply = harness
        .send(get("/v1/nothing/here"))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        "application/problem+json"
    );
    assert_eq!(reply.body["type"], "urn:riffle:problem:request.not_found");
    assert_eq!(reply.body["status"], 404);
    assert!(
        reply.body["title"]
            .as_str()
            .is_some_and(|title| !title.is_empty())
    );
}

#[tokio::test]
async fn a_body_in_the_wrong_shape_is_refused_before_the_route_runs() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let reply = harness
        .send(person.signed(post("/v1/accounts/consents", json!(["not", "a", "grant"]))))
        .await;
    reply.refused(StatusCode::BAD_REQUEST, "request.body_malformed");
    let reply = harness
        .send(person.signed(get("/v1/accounts/security-events?page_size=many")))
        .await;
    reply.refused(StatusCode::BAD_REQUEST, "request.query_malformed");
}

#[tokio::test]
async fn a_route_that_needs_someone_signed_in_says_so() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let stranger = Person::stranger();
    for path in [
        "/v1/accounts/me",
        "/v1/notifications",
        "/v1/moderation/blocks",
        "/v1/social/following",
    ] {
        harness
            .send(stranger.anonymous(get(path)))
            .await
            .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    }
}

#[tokio::test]
async fn a_change_sent_by_another_sites_page_is_refused_and_a_read_is_not() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let grant = json!({ "purpose": "miss_report", "text_version": "2026-12" });

    let from_elsewhere = person
        .signed(post("/v1/accounts/consents", grant.clone()))
        .header("sec-fetch-site", "cross-site");
    harness
        .send(from_elsewhere)
        .await
        .refused(StatusCode::FORBIDDEN, "request.cross_origin");
    let old_browser = person
        .signed(post("/v1/accounts/consents", grant.clone()))
        .without("sec-fetch-site")
        .header("origin", "https://elsewhere.test");
    harness
        .send(old_browser)
        .await
        .refused(StatusCode::FORBIDDEN, "request.cross_origin");
    let no_page_but_a_cookie = person
        .signed(delete("/v1/accounts/consents/miss_report"))
        .without("sec-fetch-site");
    harness
        .send(no_page_but_a_cookie)
        .await
        .refused(StatusCode::FORBIDDEN, "request.cross_origin");

    let read = person
        .signed(get("/v1/accounts/consents"))
        .header("sec-fetch-site", "cross-site");
    harness.send(read).await.expect(StatusCode::OK);
    let own_page = person
        .signed(post("/v1/accounts/consents", grant))
        .header("origin", crate::harness::ORIGIN);
    harness
        .send(own_page.without("sec-fetch-site"))
        .await
        .expect(StatusCode::OK);
}

#[tokio::test]
async fn a_signed_in_caller_is_held_to_each_areas_budget_and_told_what_is_left() {
    let Some(harness) = Harness::with(|config| {
        config.read = Limit::per_minute("read", 3);
        config.write = Limit::per_minute("write", 1);
    })
    .await
    else {
        return;
    };
    let person = harness.person().await;

    for remaining in (0..3).rev() {
        let reply = harness
            .send(person.signed(get("/v1/social/following")))
            .await
            .expect(StatusCode::OK);
        assert_eq!(reply.headers["ratelimit-limit"], "3");
        assert_eq!(
            reply.headers["ratelimit-remaining"],
            remaining.to_string().as_str()
        );
    }
    let refused = harness
        .send(person.signed(get("/v1/social/following")))
        .await;
    let refused = refused.refused(StatusCode::TOO_MANY_REQUESTS, "request.rate_limited");
    let retry_after: u64 = refused.headers[header::RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=60).contains(&retry_after), "{retry_after}");

    // Each area keeps its own count, and changes are counted apart from reads.
    harness
        .send(person.signed(get("/v1/moderation/blocks")))
        .await
        .expect(StatusCode::OK);
    let other = harness.person().await;
    let path = format!("/v1/moderation/blocks/{}", other.user);
    harness
        .send(person.signed(crate::harness::put(&path, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(person.signed(delete(&path)))
        .await
        .refused(StatusCode::TOO_MANY_REQUESTS, "request.rate_limited");

    // Someone else is counted on their own.
    harness
        .send(other.signed(get("/v1/social/following")))
        .await
        .expect(StatusCode::OK);
}

#[tokio::test]
async fn the_published_description_is_the_one_the_code_generates() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let generated = riffle_service::description();
    let committed = std::fs::read_to_string(service_root().join("contracts/openapi.yaml"))
        .expect("the description is committed");
    assert!(
        generated.to_yaml().expect("the description is YAML") == committed,
        "service/contracts/openapi.yaml is out of date: run `cargo run -p riffle-service -- openapi > service/contracts/openapi.yaml`"
    );

    let served = harness
        .send(get("/v1/openapi.json"))
        .await
        .expect(StatusCode::OK);
    assert_eq!(served.body, serde_json::to_value(&generated).unwrap());
}

#[tokio::test]
async fn no_two_areas_give_one_schema_name_to_different_shapes() {
    let mut named = BTreeMap::new();
    let mut clashes = Vec::new();
    for (area, description) in riffle_service::area_descriptions() {
        let schemas = description
            .components
            .map(|c| c.schemas)
            .unwrap_or_default();
        for (name, schema) in schemas {
            let shape = serde_json::to_value(schema).unwrap();
            match named.get(&name) {
                Some((first, seen)) if *seen != shape => {
                    clashes.push(format!("{name} ({first} and {area})"));
                }
                Some(_) => {}
                None => {
                    named.insert(name, (area, shape));
                }
            }
        }
    }
    assert!(
        clashes.is_empty(),
        "two areas give these schema names different shapes: {}",
        clashes.join("; ")
    );
}

#[tokio::test]
async fn every_route_in_the_description_answers_a_refusal_as_a_problem_document() {
    let generated = riffle_service::description();
    for (path, item) in &generated.paths.paths {
        let operations = [&item.get, &item.put, &item.post, &item.delete, &item.patch];
        for operation in operations.into_iter().flatten() {
            let refusal = operation.responses.responses.get("default");
            assert!(refusal.is_some(), "{path} does not describe its refusals");
        }
    }
}
