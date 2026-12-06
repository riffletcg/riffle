//! Events: held for a group, registered for with a submitted list that locks when the event
//! starts, paired round by round, and judged from the table.

use axum::http::StatusCode;
use riffle_service_kernel::SpaceId;
use serde_json::{Value, json};

use crate::harness::{Harness, Person, get, post, put};
use crate::lists::saved;
use crate::moderation::notices;
use crate::social::group_of;

async fn create(harness: &Harness, organiser: &Person, group: &str) -> String {
    let made = harness
        .send(organiser.signed(post(
            "/v1/events/events",
            json!({ "group_id": group, "game_id": "mtg", "format": "modern", "kind": "tournament",
                    "name": "Friday Modern", "starts_at": "2026-12-04T19:00:00Z" }),
        )))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(made.body["state"], "open");
    format!(
        "/v1/events/events/{}",
        made.body["event_id"].as_str().unwrap()
    )
}

fn ids(reply: &Value) -> Vec<Value> {
    reply
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["event_id"].clone())
        .collect()
}

#[tokio::test]
async fn an_event_runs_from_registration_through_a_round_to_its_standings() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let organiser = harness.person().await;
    let first = saved(&harness, "private").await;
    let (second, outsider) = (harness.person().await, harness.person().await);
    let group = group_of(&harness, &organiser, &[&first, &second]).await;
    let event = create(&harness, &organiser, &group).await;
    let seen = |person: &Person| {
        let call = person.signed(get("/v1/events/events"));
        async { ids(&harness.send(call).await.expect(StatusCode::OK).body) }
    };
    assert_eq!(seen(&first).await.len(), 1);
    assert!(
        seen(&outsider).await.is_empty(),
        "an event is seen by its group alone"
    );
    harness
        .send(outsider.signed(put(&format!("{event}/registration"), json!(null))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(organiser.signed(post(&format!("{event}/start"), json!(null))))
        .await
        .refused(StatusCode::CONFLICT, "events.cannot_start");

    for player in [&first, &second] {
        harness
            .send(player.signed(put(&format!("{event}/registration"), json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    let submission = json!({ "space_id": SpaceId::from(first.user), "list_id": "burn" });
    harness
        .send(second.signed(put(
            &format!("{event}/registration/list"),
            submission.clone(),
        )))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "events.list_unreadable");
    harness
        .send(first.signed(put(
            &format!("{event}/registration/list"),
            submission.clone(),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(first.signed(get(&format!("{event}/registrations"))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    let registrations = harness
        .send(organiser.signed(get(&format!("{event}/registrations"))))
        .await
        .expect(StatusCode::OK);
    assert!(
        registrations.body[0]["list_text"]
            .as_str()
            .is_some_and(|text| text.contains("Lightning Bolt")),
        "the organiser reads the list as it was submitted: {}",
        registrations.body
    );

    let started = harness
        .send(organiser.signed(post(&format!("{event}/start"), json!(null))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (
            started.body["state"].as_str(),
            started.body["registered"].as_i64()
        ),
        (Some("running"), Some(2))
    );
    harness
        .send(first.signed(put(&format!("{event}/registration/list"), submission)))
        .await
        .refused(StatusCode::CONFLICT, "events.registration_closed");

    let paired = harness
        .send(organiser.signed(post(&format!("{event}/rounds"), json!(null))))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(
        paired.body.as_array().unwrap().len(),
        1,
        "two players, one table"
    );
    harness
        .send(organiser.signed(post(&format!("{event}/rounds"), json!(null))))
        .await
        .refused(StatusCode::CONFLICT, "events.round_unfinished");
    let table = &paired.body[0];
    let call = harness
        .send(second.signed(post(
            &format!("{event}/judge-calls"),
            json!({ "round": 1, "table_no": 1 }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let told: Vec<Value> = notices(&harness, &organiser)
        .await
        .iter()
        .map(|notice| notice["kind"].clone())
        .collect();
    assert!(told.contains(&json!("events.judge_called")), "{told:?}");
    harness
        .send(second.signed(get(&format!("{event}/judge-calls"))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    let calls = |person: &Person| {
        let call = person.signed(get(&format!("{event}/judge-calls")));
        async { harness.send(call).await.expect(StatusCode::OK).body }
    };
    let waiting = calls(&organiser).await;
    assert_eq!(
        (
            waiting[0]["call_id"].clone(),
            waiting[0]["resolved_at"].clone()
        ),
        (call.body["call_id"].clone(), Value::Null),
        "the organiser sees the call, not yet resolved: {waiting}"
    );
    harness
        .send(organiser.signed(put(
            &format!(
                "{event}/judge-calls/{}",
                call.body["call_id"].as_str().unwrap()
            ),
            json!({ "resolution": "Warning for a missed trigger." }),
        )))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        calls(&organiser).await[0]["resolution"],
        "Warning for a missed trigger."
    );
    harness
        .send(outsider.signed(put(
            &format!("{event}/rounds/1/tables/1/result"),
            json!({ "first_wins": 2, "second_wins": 0, "draws": 0 }),
        )))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(first.signed(put(
            &format!("{event}/rounds/1/tables/1/result"),
            json!({ "first_wins": 2, "second_wins": 0, "draws": 0 }),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    let standings = harness
        .send(second.signed(get(&format!("{event}/standings"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        standings.body[0]["user_id"], table["first_id"],
        "the winner leads"
    );
    assert_eq!(standings.body[0]["points"], 3);
    assert_eq!(standings.body[1]["points"], 0);
}

#[tokio::test]
async fn a_player_sees_their_own_registration_and_shares_one_version_of_a_private_list() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (organiser, player, other) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    let group = group_of(&harness, &organiser, &[&player, &other]).await;
    let event = create(&harness, &organiser, &group).await;
    let registration = |person: &Person| {
        let call = person.signed(get(&event));
        async { harness.send(call).await.expect(StatusCode::OK).body["registration"].clone() }
    };
    assert_eq!(
        registration(&player).await,
        Value::Null,
        "not registered yet"
    );
    for person in [&player, &other] {
        harness
            .send(person.signed(put(&format!("{event}/registration"), json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    let own = registration(&player).await;
    assert_eq!(
        (own["user_id"].clone(), own["submitted_at"].clone()),
        (json!(player.user), Value::Null),
        "the reader sees their own registration and no other: {own}"
    );

    let submit = format!("{event}/registration/list");
    for text in ["", "# only a comment"] {
        let shared = json!({ "list_id": "burn", "version_id": "burn-2", "text": text });
        harness
            .send(player.signed(put(&submit, shared)))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "events.list_malformed");
    }
    let shared = json!({ "list_id": "burn", "version_id": "burn-2", "text": "4 Lightning Bolt\n4 Monastery Swiftspear" });
    harness
        .send(player.signed(put(&submit, shared)))
        .await
        .expect(StatusCode::NO_CONTENT);
    let own = registration(&player).await;
    assert_eq!(
        (own["list_version"].as_str(), own["list_text"].as_str()),
        (
            Some("burn-2"),
            Some("4 Lightning Bolt\n4 Monastery Swiftspear")
        )
    );
    assert_eq!(
        registration(&other).await["list_text"],
        Value::Null,
        "another player does not read it"
    );
    let registrations = harness
        .send(organiser.signed(get(&format!("{event}/registrations"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        registrations.body[0]["list_text"], "4 Lightning Bolt\n4 Monastery Swiftspear",
        "the organiser reads the version that was shared"
    );
    assert_eq!(
        registration(&organiser).await,
        Value::Null,
        "the organiser did not register"
    );
}
