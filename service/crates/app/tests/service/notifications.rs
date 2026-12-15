//! Notifications: the list a user reads, the other channels they ask for, the live stream of
//! new notices, and notices written with a change and delivered through the outbox.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use axum::middleware::from_fn_with_state;
use http_body_util::BodyExt;
use riffle_service_accounts::SESSION_COOKIE;
use riffle_service_kernel::db;
use riffle_service_kernel::{Problem, Result};
use riffle_service_notifications::outside::{self, Outside};
use riffle_service_notifications::{Kind, Notice, Notifications};
use riffle_service_outbox::{Consumer, Event, Relay, Schedule};
use serde_json::{Value, json};
use time::OffsetDateTime;
use tower::ServiceExt;
use url::Url;
use utoipa_axum::router::OpenApiRouter;
use uuid::Uuid;

use crate::harness::{Harness, Person, delete, get, post};

/// A notice of a kind the service sends, numbered in its payload.
fn notice(kind: &str, number: i64) -> Notice {
    Notice {
        kind: Kind::named(kind).expect("a kind the service sends"),
        payload: json!({ "number": number }),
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

/// The numbers of the notices on a page of the list, in its order.
fn listed_numbers(listed: &Value) -> Vec<i64> {
    listed["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|item| item["payload"]["number"].as_i64().unwrap())
        .collect()
}

async fn subscribe(harness: &Harness, person: &Person, body: Value) -> crate::harness::Reply {
    harness
        .send(person.signed(post("/v1/notifications/subscriptions", body)))
        .await
}

/// A browser's Web Push subscription at a push service's address, as the text a client
/// sends. The keys are those of RFC 8291's example.
fn push_subscription(path: &str) -> String {
    json!({
        "endpoint": format!("https://push.example.com{path}"),
        "keys": {
            "p256dh": "BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4",
            "auth": "BTBZMqHH6r4Tts7J_aSIgg",
        },
    })
    .to_string()
}

/// Write a notice in a change of the social area's own, as any area does in the
/// transaction that makes the change, and commit the change or roll it back.
async fn written(harness: &Harness, person: &Person, notice: &Notice, commit: bool) {
    let area = harness.role(&db::runtime_role(riffle_service_social::AREA));
    let mut tx = area.acting(person.user, person.user.into()).await.unwrap();
    riffle_service_notifications::notice(&mut tx, person.user, notice)
        .await
        .expect("a notice is written with the change");
    if commit {
        tx.commit().await.unwrap();
    } else {
        tx.rollback().await.unwrap();
    }
}

/// A relay over the social area's outbox that hands its events to one notifications area.
fn relay(harness: &Harness, area: Notifications, schedule: Schedule) -> Relay {
    Relay::new(
        harness.role(db::RELAY),
        vec![riffle_service_social::AREA],
        vec![Arc::new(area)],
    )
    .with_schedule(schedule)
}

async fn drain(relay: &Relay) {
    while relay.deliver().await.expect("the relay reads the outbox") > 0 {}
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
    assert_eq!(listed_numbers(&first), [2, 1]);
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
    assert_eq!(listed_numbers(&second), [0]);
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
    let device = push_subscription("/device-1");
    let push = subscribe(
        &harness,
        &person,
        json!({ "kind": "*", "channel": "push", "endpoint": device }),
    )
    .await;
    assert_eq!(
        push.expect(StatusCode::CREATED).body["endpoint"],
        device,
        "a push subscription is kept in its standard form"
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
    let long = format!("https://hooks.example.com/{}", "a".repeat(1024));
    for (channel, endpoint) in [("webhook", long.clone()), ("push", "x".repeat(1025))] {
        let body = json!({ "kind": "*", "channel": channel, "endpoint": endpoint });
        let refused = subscribe(&harness, &person, body)
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
        assert_eq!(refused.body["params"]["field"], "endpoint");
    }
    for address in [
        "http://hooks.example.com/",
        "https://localhost/",
        "https://10.0.0.1/",
        "https://[::1]/",
        "https://169.254.169.254/",
        "https://hooks.example.com:8443/",
    ] {
        let body = json!({ "kind": "*", "channel": "webhook", "endpoint": address });
        subscribe(&harness, &person, body).await.refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "notifications.webhook_refused",
        );
    }
    let at = |endpoint: &str| {
        let mut subscription: Value = serde_json::from_str(&push_subscription("/")).unwrap();
        subscription["endpoint"] = json!(endpoint);
        subscription.to_string()
    };
    let mut keyless: Value = serde_json::from_str(&push_subscription("/")).unwrap();
    keyless["keys"]["p256dh"] = json!("bm90IGEga2V5");
    for subscription in [
        at("http://push.example.com/"),
        at("https://127.0.0.1/"),
        at("https://push.internal/"),
        keyless.to_string(),
    ] {
        let body = json!({ "kind": "*", "channel": "push", "endpoint": subscription });
        subscribe(&harness, &person, body).await.refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "notifications.push_refused",
        );
    }
    let token = json!({ "kind": "*", "channel": "push", "endpoint": "apns-device-token" });
    subscribe(&harness, &person, token).await.refused(
        StatusCode::UNPROCESSABLE_ENTITY,
        "notifications.channel_unavailable",
    );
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
    let device = push_subscription("/carried");
    subscribe(
        &harness,
        &person,
        json!({ "kind": "*", "channel": "push", "endpoint": device }),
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
        ["Someone followed you on Riffle."],
        "mail carries only the kind asked for, in its words"
    );

    let pushes: Vec<_> = harness
        .carried
        .pushes
        .lock()
        .unwrap()
        .iter()
        .filter(|(token, _)| *token == device)
        .map(|(_, kind)| kind.clone())
        .collect();
    assert_eq!(pushes, ["social.followed", "moderation.decision"]);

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
        json!({ "kind": "*", "channel": "push", "endpoint": push_subscription("/") }),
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
    for (path, refusal) in [
        (
            "/v1/notifications/stream",
            "notifications.stream_unavailable",
        ),
        (
            "/v1/notifications/push/key",
            "notifications.push_unavailable",
        ),
    ] {
        let asked = request(&person, Method::GET, path, None);
        assert_eq!(
            code(&routes, asked).await,
            (StatusCode::SERVICE_UNAVAILABLE, refusal.to_owned())
        );
    }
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

#[tokio::test]
async fn the_push_key_is_made_once_and_is_a_public_p256_point() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let first = harness
        .send(person.signed(get("/v1/notifications/push/key")))
        .await
        .expect(StatusCode::OK)
        .body;
    let again = harness
        .send(Person::stranger().anonymous(get("/v1/notifications/push/key")))
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(first, again, "every caller and copy signs with one key");
    let key = first["key"].as_str().expect("the key is text");
    assert_eq!(
        key.len(),
        87,
        "an uncompressed point in unpadded base64url: {key}"
    );
    assert!(
        key.starts_with('B'),
        "an uncompressed point starts with 4: {key}"
    );
}

/// The event a notice became in the social area's outbox.
async fn outboxed(harness: &Harness, user: Uuid) -> Event {
    let mut admin = harness.database.admin().await;
    let (event_id, kind, payload, created_at): (Uuid, String, Value, OffsetDateTime) =
        sqlx::query_as(
            "SELECT event_id, kind, payload, created_at FROM social.outbox \
             WHERE user_id = $1 AND kind = $2",
        )
        .bind(user)
        .bind(riffle_service_notifications::NOTICE)
        .fetch_one(&mut admin)
        .await
        .expect("the notice waits in the outbox");
    Event {
        area: riffle_service_social::AREA,
        event_id,
        kind,
        user_id: Some(user),
        payload,
        created_at,
    }
}

#[tokio::test]
async fn a_notice_written_with_a_change_is_told_once_through_the_relay_and_never_if_the_change_rolls_back()
 {
    let Some(harness) = Harness::alone("notices_relayed").await else {
        return;
    };
    let person = harness.person().await;
    let device = push_subscription("/relayed");
    subscribe(
        &harness,
        &person,
        json!({ "kind": "*", "channel": "push", "endpoint": device }),
    )
    .await
    .expect(StatusCode::CREATED);
    written(&harness, &person, &notice("trading.offered", 1), false).await;
    written(&harness, &person, &notice("trading.offered", 2), true).await;
    let list = || harness.send(person.signed(get("/v1/notifications")));
    assert_eq!(
        listed_numbers(&list().await.body),
        Vec::<i64>::new(),
        "nothing is told before the relay hands the notice over"
    );

    // Delivery is at least once: the same event heard again tells nobody anything new.
    let event = outboxed(&harness, person.user.0).await;
    let area = harness.service.notifications.clone();
    for _v in 0..2 {
        area.consume(&event).await.expect("the notice is delivered");
    }
    drain(&relay(&harness, area, Schedule::default())).await;

    assert_eq!(listed_numbers(&list().await.body), [2]);
    let pushed = harness
        .carried
        .pushes
        .lock()
        .unwrap()
        .iter()
        .filter(|(token, _)| *token == device)
        .count();
    assert_eq!(pushed, 1);
}

/// Fails the first post to each webhook, and answers every push as a push service does for
/// a device that unsubscribed.
#[derive(Default)]
struct Flaky {
    posts: Mutex<Vec<Url>>,
    pushes: Mutex<u32>,
}

#[async_trait::async_trait]
impl Outside for Flaky {
    async fn push(&self, _token: &str, _kind: &str, _summary: &str) -> Result<()> {
        *self.pushes.lock().unwrap() += 1;
        Err(outside::gone())
    }

    async fn post(&self, url: &Url, _signature: &str, _body: &str) -> Result<()> {
        let mut posts = self.posts.lock().unwrap();
        posts.push(url.clone());
        if posts.iter().filter(|posted| *posted == url).count() == 1 {
            Err(Problem::unavailable(
                "test.unreachable",
                "Unreachable for the test.",
            ))
        } else {
            Ok(())
        }
    }
}

#[tokio::test]
async fn a_channel_that_fails_is_tried_again_alone_and_a_forgotten_device_ends_its_subscription() {
    let Some(harness) = Harness::alone("notices_retried").await else {
        return;
    };
    let person = harness.person().await;
    for (channel, endpoint) in [
        ("email", None),
        (
            "webhook",
            Some("https://hooks.example.com/flaky".to_owned()),
        ),
        ("push", Some(push_subscription("/forgotten"))),
    ] {
        let body = json!({ "kind": "*", "channel": channel, "endpoint": endpoint });
        subscribe(&harness, &person, body)
            .await
            .expect(StatusCode::CREATED);
    }
    let flaky = Arc::new(Flaky::default());
    let area = Notifications::new(
        &harness.database.settings,
        harness.service.accounts.clone(),
        harness.mail.clone(),
        Some(flaky.clone()),
        None,
    )
    .expect("the area builds");
    let relay = relay(
        &harness,
        area,
        Schedule {
            first_wait: Duration::ZERO,
            ..Schedule::default()
        },
    );
    drain(&relay).await;

    written(&harness, &person, &notice("trading.offered", 1), true).await;
    assert_eq!(relay.deliver().await.unwrap(), 0, "the webhook failed");
    assert_eq!(relay.deliver().await.unwrap(), 1, "and is tried again");
    assert_eq!(flaky.posts.lock().unwrap().len(), 2);
    assert_eq!(*flaky.pushes.lock().unwrap(), 1);
    let mailed = harness
        .mail
        .sent()
        .into_iter()
        .filter(|message| {
            message.to == person.email && message.text == "Someone offered you a trade."
        })
        .count();
    assert_eq!(mailed, 1, "what was carried is not carried again");

    let mut admin = harness.database.admin().await;
    let deliveries: Vec<(String, String)> = sqlx::query_as(
        "SELECT channel, state FROM notifications.deliveries WHERE user_id = $1 ORDER BY channel",
    )
    .bind(person.user.0)
    .fetch_all(&mut admin)
    .await
    .unwrap();
    let delivered = |channel: &str| (channel.to_owned(), "delivered".to_owned());
    assert_eq!(
        deliveries,
        [
            delivered("email"),
            delivered("in_app"),
            delivered("webhook")
        ]
    );
    let channels: Vec<String> = harness
        .send(person.signed(get("/v1/notifications/subscriptions")))
        .await
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|subscription| subscription["channel"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(channels, ["email", "webhook"]);
}

#[tokio::test]
async fn a_notice_read_more_than_a_year_ago_is_swept_and_an_unread_one_stays() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let reader = harness.person().await;
    for number in [1, 2, 3] {
        tell(&harness, &reader, &notice("social.followed", number)).await;
    }
    let listed = harness
        .send(reader.signed(get("/v1/notifications")))
        .await
        .body;
    let id_of = |number: i64| {
        listed["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["payload"]["number"] == number)
            .unwrap()["delivery_id"]
            .as_i64()
            .unwrap()
    };
    for number in [1, 2] {
        harness
            .send(reader.signed(post(
                &format!("/v1/notifications/{}/read", id_of(number)),
                json!({}),
            )))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    let mut admin = harness.database.admin().await;
    sqlx::query(
        "UPDATE notifications.deliveries SET read_at = now() - interval '366 days' WHERE delivery_id = $1",
    )
    .bind(id_of(1))
    .execute(&mut admin)
    .await
    .unwrap();
    sqlx::query(
        "UPDATE notifications.deliveries SET created_at = now() - interval '2 years' WHERE delivery_id = $1",
    )
    .bind(id_of(3))
    .execute(&mut admin)
    .await
    .unwrap();

    harness.service.notifications.sweep().await.unwrap();
    let left = harness
        .send(reader.signed(get("/v1/notifications")))
        .await
        .body;
    let mut numbers = listed_numbers(&left);
    numbers.sort_unstable();
    assert_eq!(
        numbers,
        [2, 3],
        "a notice read within the year, and one never read, stay"
    );
}
