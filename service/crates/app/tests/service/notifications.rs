//! Notifications: the list a user reads, the other channels they ask for, and the live
//! stream of new notices.

use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use axum::middleware::from_fn_with_state;
use http_body_util::BodyExt;
use riffle_service_accounts::SESSION_COOKIE;
use riffle_service_notifications::{Notice, Notifications};
use serde_json::{Value, json};
use tower::ServiceExt;
use utoipa_axum::router::OpenApiRouter;

use crate::harness::{Harness, Person, delete, get, post};

fn notice(kind: &'static str, number: i64) -> Notice {
    Notice {
        kind,
        payload: json!({ "number": number }),
        summary: format!("Notice number {number}."),
    }
}

async fn tell(harness: &Harness, person: &Person, notice: &Notice) {
    harness
        .service
        .notifications
        .notify(person.user, notice)
        .await
        .expect("a notice is recorded");
}

async fn subscribe(harness: &Harness, person: &Person, body: Value) -> crate::harness::Reply {
    harness
        .send(person.signed(post("/v1/notifications/subscriptions", body)))
        .await
}

#[tokio::test]
async fn notices_are_listed_newest_first_a_page_at_a_time() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    for number in 0..3 {
        tell(&harness, &person, &notice("social.followed", number)).await;
    }
    let first = harness
        .send(person.signed(get("/v1/notifications?page_size=2")))
        .await
        .expect(StatusCode::OK)
        .body;
    let numbers = |page: &Value| -> Vec<i64> {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["payload"]["number"].as_i64().unwrap())
            .collect()
    };
    assert_eq!(numbers(&first), [2, 1]);
    assert_eq!(first["items"][0]["kind"], "social.followed");
    assert_eq!(first["items"][0]["read_at"], Value::Null);
    let token = first["next_page_token"]
        .as_str()
        .expect("there is a second page");
    let path = format!("/v1/notifications?page_size=2&page_token={token}");
    let second = harness
        .send(person.signed(get(&path)))
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(numbers(&second), [0]);
    assert!(second.get("next_page_token").is_none());
    harness
        .send(person.signed(get("/v1/notifications?page_token=nope")))
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "request.page_token_invalid",
        );
}

#[tokio::test]
async fn a_notice_is_marked_read_once_and_only_by_its_reader() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (reader, other) = (harness.person().await, harness.person().await);
    tell(&harness, &reader, &notice("social.followed", 7)).await;
    let listed = harness
        .send(reader.signed(get("/v1/notifications")))
        .await
        .body;
    let id = listed["items"][0]["delivery_id"]
        .as_i64()
        .expect("a notice has an id");
    let path = format!("/v1/notifications/{id}/read");

    harness
        .send(other.signed(post(&path, json!({}))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    assert_eq!(
        harness
            .send(other.signed(get("/v1/notifications")))
            .await
            .body["items"],
        json!([])
    );

    harness
        .send(reader.signed(post(&path, json!({}))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let read_at = harness
        .send(reader.signed(get("/v1/notifications")))
        .await
        .body["items"][0]["read_at"]
        .clone();
    assert!(read_at.is_string());
    harness
        .send(reader.signed(post(&path, json!({}))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let again = harness
        .send(reader.signed(get("/v1/notifications")))
        .await
        .body["items"][0]["read_at"]
        .clone();
    assert_eq!(
        again, read_at,
        "reading a notice twice keeps the first time"
    );

    for missing in [
        "/v1/notifications/999999999/read",
        "/v1/notifications/not-a-number/read",
    ] {
        harness
            .send(reader.signed(post(missing, json!({}))))
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
    }
}

#[tokio::test]
async fn notifications_need_someone_signed_in() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let stranger = Person::stranger();
    for path in [
        "/v1/notifications",
        "/v1/notifications/subscriptions",
        "/v1/notifications/stream",
    ] {
        harness
            .send(stranger.anonymous(get(path)))
            .await
            .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    }
    let body = json!({ "kind": "*", "channel": "email" });
    harness
        .send(stranger.anonymous(post("/v1/notifications/subscriptions", body)))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn a_token_reads_notices_only_with_its_scope_and_changes_nothing_without_one() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let made = post(
        "/v1/accounts/tokens",
        json!({ "name": "reader", "scopes": ["notifications:read"] }),
    );
    let token = harness
        .send(person.signed(made))
        .await
        .expect(StatusCode::CREATED)
        .body["secret"]
        .as_str()
        .unwrap()
        .to_owned();
    harness
        .send(person.bearing(&token, get("/v1/notifications")))
        .await
        .expect(StatusCode::OK);
    let body = json!({ "kind": "*", "channel": "email" });
    let refused = harness
        .send(person.bearing(&token, post("/v1/notifications/subscriptions", body)))
        .await
        .refused(StatusCode::FORBIDDEN, "request.scope_required");
    assert_eq!(refused.body["params"]["scope"], "notifications:write");
}

#[tokio::test]
async fn subscriptions_are_added_listed_and_removed_for_each_channel() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (person, other) = (harness.person().await, harness.person().await);
    let email = subscribe(
        &harness,
        &person,
        json!({ "kind": "social.followed", "channel": "email" }),
    )
    .await;
    let email = email.expect(StatusCode::CREATED).body;
    assert_eq!(email["endpoint"], Value::Null);
    assert!(email.get("secret").is_none());
    let push = subscribe(
        &harness,
        &person,
        json!({ "kind": "*", "channel": "push", "endpoint": "device-token-1" }),
    )
    .await;
    assert_eq!(
        push.expect(StatusCode::CREATED).body["endpoint"],
        "device-token-1"
    );
    let hook = json!({ "kind": "social.followed", "channel": "webhook", "endpoint": "https://hooks.example.com/riffle" });
    let hook = subscribe(&harness, &person, hook)
        .await
        .expect(StatusCode::CREATED)
        .body;
    assert!(
        hook["secret"]
            .as_str()
            .expect("a new webhook shows its secret once")
            .starts_with("whsec")
    );

    let listed = harness
        .send(person.signed(get("/v1/notifications/subscriptions")))
        .await
        .expect(StatusCode::OK)
        .body;
    let listed = listed.as_array().unwrap();
    assert_eq!(listed.len(), 3);
    assert!(
        listed
            .iter()
            .all(|subscription| subscription.get("secret").is_none()),
        "a secret is never shown again"
    );
    let empty = harness
        .send(other.signed(get("/v1/notifications/subscriptions")))
        .await
        .body;
    assert_eq!(empty, json!([]));

    subscribe(
        &harness,
        &person,
        json!({ "kind": "social.followed", "channel": "email" }),
    )
    .await
    .refused(StatusCode::CONFLICT, "notifications.subscribed");

    let path = format!(
        "/v1/notifications/subscriptions/{}",
        email["subscription_id"].as_str().unwrap()
    );
    harness
        .send(other.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(person.signed(delete(&path)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(person.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let left = harness
        .send(person.signed(get("/v1/notifications/subscriptions")))
        .await
        .body;
    assert_eq!(left.as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn a_subscription_in_the_wrong_form_is_refused_by_field() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    for (body, field) in [
        (json!({ "kind": "followed", "channel": "email" }), "kind"),
        (
            json!({ "kind": "Social.Followed", "channel": "email" }),
            "kind",
        ),
        (
            json!({ "kind": "*", "channel": "sms", "endpoint": "+15550100" }),
            "channel",
        ),
        (
            json!({ "kind": "*", "channel": "email", "endpoint": "someone@riffle.test" }),
            "endpoint",
        ),
        (json!({ "kind": "*", "channel": "push" }), "endpoint"),
        (json!({ "kind": "*", "channel": "webhook" }), "endpoint"),
    ] {
        let refused = subscribe(&harness, &person, body)
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
        assert_eq!(refused.body["params"]["field"], field);
    }
    for address in [
        "http://hooks.example.com/",
        "https://localhost/",
        "https://10.0.0.1/",
        "https://hooks.example.com:8443/",
    ] {
        let body = json!({ "kind": "*", "channel": "webhook", "endpoint": address });
        subscribe(&harness, &person, body).await.refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "notifications.webhook_refused",
        );
    }
    subscribe(&harness, &person, json!({ "kind": "*" }))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.body_malformed");
}

#[tokio::test]
async fn a_notice_goes_to_the_list_and_to_every_channel_asked_for_its_kind() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    subscribe(
        &harness,
        &person,
        json!({ "kind": "social.followed", "channel": "email" }),
    )
    .await
    .expect(StatusCode::CREATED);
    subscribe(
        &harness,
        &person,
        json!({ "kind": "*", "channel": "push", "endpoint": "carried-token" }),
    )
    .await
    .expect(StatusCode::CREATED);
    let hook = json!({ "kind": "social.followed", "channel": "webhook", "endpoint": "https://hooks.example.com/carried" });
    subscribe(&harness, &person, hook)
        .await
        .expect(StatusCode::CREATED);

    tell(&harness, &person, &notice("social.followed", 1)).await;
    tell(&harness, &person, &notice("moderation.decision", 2)).await;

    let mailed: Vec<_> = harness
        .mail
        .sent()
        .into_iter()
        .filter(|message| message.to == person.email && message.subject == "A notice from Riffle")
        .collect();
    let summaries: Vec<&str> = mailed.iter().map(|message| message.text.as_str()).collect();
    assert_eq!(
        summaries,
        ["Notice number 1."],
        "mail carries only the kind asked for"
    );

    let pushes: Vec<_> = harness
        .carried
        .pushes
        .lock()
        .unwrap()
        .iter()
        .filter(|(token, _)| token == "carried-token")
        .cloned()
        .collect();
    assert_eq!(
        pushes,
        [
            ("carried-token".to_owned(), "social.followed".to_owned()),
            ("carried-token".to_owned(), "moderation.decision".to_owned()),
        ]
    );

    let posts: Vec<_> = harness
        .carried
        .posts
        .lock()
        .unwrap()
        .iter()
        .filter(|(url, _, _)| url.path() == "/carried")
        .cloned()
        .collect();
    assert_eq!(posts.len(), 1);
    let (_, signature, body) = &posts[0];
    assert!(
        signature.starts_with("t=") && signature.contains(",v1="),
        "{signature}"
    );
    assert_eq!(
        serde_json::from_str::<Value>(body).unwrap(),
        json!({ "kind": "social.followed", "payload": { "number": 1 } })
    );

    let listed = harness
        .send(person.signed(get("/v1/notifications")))
        .await
        .body;
    assert_eq!(
        listed["items"].as_array().unwrap().len(),
        2,
        "the list holds each notice once, whatever else carried it"
    );
}

/// The notifications area alone, with neither a carrier for push and webhooks nor a live
/// channel, behind the recognition of who a request acts for.
fn without_carriers(harness: &Harness) -> Router {
    let accounts = harness.service.accounts.clone();
    let area = Notifications::new(
        &harness.database.settings,
        accounts.clone(),
        harness.mail.clone(),
        None,
        None,
    )
    .expect("the area builds");
    let (routes, _) = OpenApiRouter::new()
        .nest("/v1/notifications", area.router())
        .split_for_parts();
    routes.layer(from_fn_with_state(
        accounts,
        riffle_service_accounts::authenticate,
    ))
}

fn request(person: &Person, method: Method, path: &str, body: Option<Value>) -> Request<Body> {
    let builder = Request::builder()
        .method(method)
        .uri(path)
        .header(
            header::USER_AGENT,
            "riffle-service-tests (tests@riffle.test)",
        )
        .header(header::ACCEPT, "application/json")
        .header(
            header::COOKIE,
            format!("{SESSION_COOKIE}={}", person.session),
        )
        .header(header::CONTENT_TYPE, "application/json");
    let body = body.map_or_else(Body::empty, |body| Body::from(body.to_string()));
    builder.body(body).unwrap()
}

async fn code(routes: &Router, request: Request<Body>) -> (StatusCode, String) {
    let response = routes.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, body["code"].as_str().unwrap_or_default().to_owned())
}

#[tokio::test]
async fn without_a_carrier_push_webhooks_and_the_stream_are_refused_and_email_is_not() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let routes = without_carriers(&harness);
    let unavailable = (
        StatusCode::UNPROCESSABLE_ENTITY,
        "notifications.channel_unavailable".to_owned(),
    );
    for body in [
        json!({ "kind": "*", "channel": "push", "endpoint": "device-token" }),
        json!({ "kind": "*", "channel": "webhook", "endpoint": "https://hooks.example.com/" }),
    ] {
        let sent = request(
            &person,
            Method::POST,
            "/v1/notifications/subscriptions",
            Some(body),
        );
        assert_eq!(code(&routes, sent).await, unavailable);
    }
    let email = json!({ "kind": "*", "channel": "email" });
    let sent = request(
        &person,
        Method::POST,
        "/v1/notifications/subscriptions",
        Some(email),
    );
    assert_eq!(code(&routes, sent).await.0, StatusCode::CREATED);
    let stream = request(&person, Method::GET, "/v1/notifications/stream", None);
    assert_eq!(
        code(&routes, stream).await,
        (
            StatusCode::SERVICE_UNAVAILABLE,
            "notifications.stream_unavailable".to_owned()
        )
    );
}

#[tokio::test]
async fn the_live_stream_names_each_new_notice_as_it_arrives() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (person, other) = (harness.person().await, harness.person().await);
    let response = harness
        .routes
        .clone()
        .oneshot(request(
            &person,
            Method::GET,
            "/v1/notifications/stream",
            None,
        ))
        .await
        .unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/event-stream"
    );

    tell(&harness, &other, &notice("social.followed", 1)).await;
    tell(&harness, &person, &notice("social.followed", 2)).await;
    let listed = harness
        .send(person.signed(get("/v1/notifications")))
        .await
        .body;
    let id = listed["items"][0]["delivery_id"].as_i64().unwrap();

    let mut body = response.into_body();
    let mut heard = String::new();
    while !heard.contains("\n\n") {
        let frame = tokio::time::timeout(Duration::from_secs(5), body.frame())
            .await
            .expect("a notice is heard within five seconds")
            .expect("the stream stays open")
            .expect("the stream does not fail");
        if let Ok(data) = frame.into_data() {
            heard.push_str(std::str::from_utf8(&data).unwrap());
        }
    }
    assert_eq!(
        heard,
        format!("event: notice\ndata: {id}\n\n"),
        "only the reader's own notice is named"
    );
}
