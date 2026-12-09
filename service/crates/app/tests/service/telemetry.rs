//! Telemetry (ADR 0050): one request is one trace that names every area it touched, and no
//! secret or personal value is ever in what the service would send.

use std::sync::OnceLock;

use axum::http::StatusCode;
use riffle_service_telemetry::Telemetry;
use riffle_service_telemetry::testing::Recorded;
use serde_json::json;
use tracing::subscriber::DefaultGuard;
use uuid::Uuid;

use crate::harness::{Call, Harness, Reply, get, post, put};
use crate::social::{handle_of, public_person};

/// The address the requests below come from, which no other test uses, and the network it
/// may be named by.
const ADDRESS: &str = "198.51.100.73";
const NETWORK: &str = "198.51.100.0/24";

/// The record every test here shares. The service takes its measures with the program's one
/// meter, so there is one record, and each test finds its own requests in it by their ids.
fn recorded() -> &'static (Telemetry, Recorded) {
    static RECORDED: OnceLock<(Telemetry, Recorded)> = OnceLock::new();
    RECORDED.get_or_init(|| {
        let (telemetry, recorded) = Recorded::start();
        telemetry.measure();
        (telemetry, recorded)
    })
}

/// The record, with this thread's spans and log lines going to it, and a harness: none when
/// no Postgres answers.
async fn recording() -> Option<(&'static Telemetry, &'static Recorded, DefaultGuard, Harness)> {
    let (telemetry, recorded) = recorded();
    let guard = tracing::subscriber::set_default(telemetry.subscriber(recorded.log()));
    let harness = Harness::start().await?;
    // A span's callsite can be registered on another test's thread, which has no subscriber,
    // while this one's is being registered; tracing may then keep it as never wanted, and its
    // spans go unrecorded. Asking every callsite again, now this subscriber is in place, before
    // the first request, settles that.
    tracing::callsite::rebuild_interest_cache();
    Some((telemetry, recorded, guard, harness))
}

fn request_id(reply: &Reply) -> String {
    reply.headers["x-request-id"].to_str().unwrap().to_owned()
}

#[tokio::test]
async fn one_request_is_one_trace_that_names_every_area_it_touched() {
    let Some((telemetry, recorded, _recording, harness)) = recording().await else {
        return;
    };
    let profile = public_person(&harness).await;
    let author = harness.person().await;

    let trace = Uuid::new_v4().simple().to_string();
    let comment =
        json!({ "kind": "social.profile", "target_id": profile.user, "body": "A fine list." });
    let commented = harness
        .send(
            author
                .signed(post("/v1/social/comments", comment))
                .header("traceparent", &format!("00-{trace}-00f067aa0ba902b7-01")),
        )
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(request_id(&commented), trace);
    telemetry.flush().unwrap();

    let spans: Vec<_> = recorded
        .spans()
        .into_iter()
        .filter(|span| span.trace == trace)
        .collect();
    let [request] = spans.as_slice() else {
        panic!("one request is one span in one trace: {spans:#?}");
    };
    assert_eq!(request.name, "POST /v1/social/comments");
    assert_eq!(request.parent, "00f067aa0ba902b7");
    assert_eq!(request.attributes["riffle.area"], "social");
    assert_eq!(request.attributes["http.response.status_code"], "201");
    let touched: Vec<&str> = request.attributes["riffle.areas"].split(',').collect();
    for area in ["accounts", "moderation", "social"] {
        assert!(touched.contains(&area), "{area} is not in {touched:?}");
    }
}

#[tokio::test]
async fn no_secret_or_personal_value_reaches_telemetry() {
    let Some((telemetry, recorded, _recording, harness)) = recording().await else {
        return;
    };
    let person = harness.person().await;
    let link = harness.emailed_token(&person.email);
    let from = |call: Call| person.signed(call).header("cf-connecting-ip", ADDRESS);
    let name = format!("Ada Quartermaine {}", std::process::id());
    let bio = format!("Plays mono-blue tempo, {}", Uuid::new_v4());
    let words = format!("Lovely sideboard plan {}", Uuid::new_v4());
    let profile =
        json!({ "handle": handle_of(&person), "display_name": name, "bio": bio, "public": true });

    let mut replies = vec![
        harness
            .send(from(put("/v1/social/profile", profile)))
            .await
            .expect(StatusCode::OK),
    ];
    let made = harness
        .send(from(post(
            "/v1/accounts/tokens",
            json!({ "name": "Deck tool", "scopes": ["social:read"] }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let token = made.body["secret"].as_str().unwrap().to_owned();
    replies.push(made);
    let comment = json!({ "kind": "social.profile", "target_id": person.user, "body": words });
    replies.push(
        harness
            .send(from(post("/v1/social/comments", comment)))
            .await
            .expect(StatusCode::CREATED),
    );
    replies.push(
        harness
            .send(
                person
                    .bearing(&token, get("/v1/social/following"))
                    .header("cf-connecting-ip", ADDRESS),
            )
            .await
            .expect(StatusCode::OK),
    );
    telemetry.flush().unwrap();

    let text = recorded.text();
    for reply in &replies {
        let id = request_id(reply);
        assert!(text.contains(&id), "request {id} is not in the record");
    }
    assert!(text.contains(NETWORK), "an address is kept as its network");
    for (what, value) in [
        ("address", ADDRESS),
        ("email address", person.email.as_str()),
        ("emailed link", link.as_str()),
        ("session", person.session.as_str()),
        ("token", token.as_str()),
        ("handle", handle_of(&person).as_str()),
        ("name", name.as_str()),
        ("profile", bio.as_str()),
        ("comment", words.as_str()),
    ] {
        assert!(!text.contains(value), "telemetry holds the {what}");
    }
}
