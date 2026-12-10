//! Events: held for a group, registered for with a submitted list that locks when the event
//! starts, planned to a number of Swiss rounds and a top cut, paired round by round, judged from the table by the judges the organiser appoints,
//! followed live from the event's page, and liked and commented on by the group. The organiser
//! enters players who have no account, and a player who erases their account after the event
//! started stays in its standings as a deleted player.

use axum::http::StatusCode;
use riffle_service_kernel::SpaceId;
use serde_json::{Value, json};

use crate::harness::{HELD_WORD, Harness, Heard, Person, delete, get, hear, post, put};
use crate::lists::saved;
use crate::moderation::notices;
use crate::social::group_of;

fn new_event(group: &str, name: &str) -> Value {
    json!({ "group_id": group, "game_id": "mtg", "format": "modern", "kind": "tournament",
            "name": name, "starts_at": "2026-12-04T19:00:00Z" })
}

/// Hold an event, and give its path.
async fn create(harness: &Harness, organiser: &Person, group: &str) -> String {
    let made = harness
        .send(organiser.signed(post("/v1/events", new_event(group, "Friday Modern"))))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(made.body["state"], "open");
    format!("/v1/events/{}", made.body["event_id"].as_str().unwrap())
}

/// The ids on a page of events.
fn ids(page: &Value) -> Vec<Value> {
    page["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|event| event["event_id"].clone())
        .collect()
}

/// Register two players for an event, start it, and pair its first round: one table.
async fn running(harness: &Harness, organiser: &Person, event: &str, players: [&Person; 2]) {
    for player in players {
        harness
            .send(player.signed(put(&format!("{event}/registration"), json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    started(harness, organiser, event).await;
}

/// Start an event and pair its first round.
async fn started(harness: &Harness, organiser: &Person, event: &str) {
    for step in ["start", "rounds"] {
        let reply = harness
            .send(organiser.signed(post(&format!("{event}/{step}"), json!(null))))
            .await;
        assert!(reply.status.is_success(), "{}", reply.body);
    }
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
        let call = person.signed(get("/v1/events"));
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
        registrations.body["items"][0]["list_text"]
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
    harness
        .send(first.signed(delete(&format!("{event}/registration"))))
        .await
        .refused(StatusCode::CONFLICT, "events.registration_closed");

    let paired = harness
        .send(organiser.signed(post(&format!("{event}/rounds"), json!(null))))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(
        paired.body["tables"].as_array().unwrap().len(),
        1,
        "two players, one table"
    );
    let round = harness
        .send(second.signed(get(&format!("{event}/rounds/1"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(round.body, paired.body, "a player reads the round's tables");
    harness
        .send(second.signed(get(&format!("{event}/rounds/2"))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(outsider.signed(get(&format!("{event}/rounds/1"))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(organiser.signed(post(&format!("{event}/rounds"), json!(null))))
        .await
        .refused(StatusCode::CONFLICT, "events.round_unfinished");
    let table = &paired.body["tables"][0];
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
        async { harness.send(call).await.expect(StatusCode::OK).body["items"].clone() }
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
    let (best, last) = (
        &standings.body["standings"][0],
        &standings.body["standings"][1],
    );
    assert_eq!(best["user_id"], table["first_id"], "the winner leads");
    assert_eq!(
        (best["place"].as_i64(), best["points"].as_i64()),
        (Some(1), Some(3))
    );
    assert_eq!(
        (last["place"].as_i64(), last["points"].as_i64()),
        (Some(2), Some(0))
    );
    assert_eq!(
        best["tiebreakers"].as_array().map(Vec::len),
        Some(3),
        "Magic breaks ties by opponents' match wins, game wins, and opponents' game wins"
    );
    assert_eq!(standings.body["problems"], json!([]));

    let plan = harness
        .send(second.signed(get(&format!("{event}/plan/recommended"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (
            plan.body["players"].as_i64(),
            plan.body["swiss_rounds"].as_i64(),
            plan.body["top_cut"].clone()
        ),
        (Some(2), Some(2), Value::Null),
        "Magic plays two players as single elimination's two rounds: {}",
        plan.body
    );
    let larger = harness
        .send(second.signed(get(&format!("{event}/plan/recommended?players=20"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (
            larger.body["swiss_rounds"].as_i64(),
            larger.body["top_cut"].as_i64()
        ),
        (Some(5), Some(8)),
        "{}",
        larger.body
    );
}

#[tokio::test]
async fn an_event_of_a_game_whose_rules_riffle_does_not_know_pairs_no_round() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let organiser = harness.person().await;
    let (first, second) = (harness.person().await, harness.person().await);
    let group = group_of(&harness, &organiser, &[&first, &second]).await;
    let unknown = json!({ "group_id": group, "game_id": "chess", "format": "rapid",
        "kind": "tournament", "name": "Rapid", "starts_at": "2026-12-04T19:00:00Z" });
    let made = harness
        .send(organiser.signed(post("/v1/events", unknown)))
        .await
        .expect(StatusCode::CREATED);
    let event = format!("/v1/events/{}", made.body["event_id"].as_str().unwrap());
    for player in [&first, &second] {
        harness
            .send(player.signed(put(&format!("{event}/registration"), json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    harness
        .send(organiser.signed(post(&format!("{event}/start"), json!(null))))
        .await
        .expect(StatusCode::OK);
    let refused = harness
        .send(organiser.signed(post(&format!("{event}/rounds"), json!(null))))
        .await
        .refused(StatusCode::CONFLICT, "events.game_unscored");
    assert!(
        !refused.body["errors"].as_array().unwrap().is_empty(),
        "the refusal carries the core's problems: {}",
        refused.body
    );
    harness
        .send(first.signed(get(&format!("{event}/standings"))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let plan = harness
        .send(first.signed(get(&format!("{event}/plan/recommended"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(plan.body["swiss_rounds"], 0, "{}", plan.body);
    assert!(
        !plan.body["problems"].as_array().unwrap().is_empty(),
        "{}",
        plan.body
    );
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
    for (text, code) in [
        ("", "request.field_malformed"),
        ("# only a comment", "events.list_malformed"),
    ] {
        let shared = json!({ "list_id": "burn", "version_id": "burn-2", "text": text });
        harness
            .send(player.signed(put(&submit, shared)))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, code);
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
        registrations.body["items"][0]["list_text"], "4 Lightning Bolt\n4 Monastery Swiftspear",
        "the organiser reads the version that was shared"
    );
    assert!(own["list_shown_id"].is_string(), "{own}");
    assert_eq!(
        registrations.body["items"][0]["list_shown_id"], own["list_shown_id"],
        "the organiser can report the list it reads"
    );
    assert_eq!(
        registration(&organiser).await,
        Value::Null,
        "the organiser did not register"
    );

    harness
        .send(other.signed(delete(&format!("{event}/registration"))))
        .await
        .expect(StatusCode::NO_CONTENT);
    assert_eq!(registration(&other).await, Value::Null, "withdrawn");
    let left = harness
        .send(organiser.signed(get(&format!("{event}/registrations"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(left.body["items"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn an_events_words_a_submitted_list_and_a_ruling_with_a_held_word_wait_for_a_person() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (organiser, first, second) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    let group = group_of(&harness, &organiser, &[&first, &second]).await;
    for (field, words) in [
        ("name", format!("A {HELD_WORD} night")),
        ("format", format!("{HELD_WORD} format")),
    ] {
        let mut held = new_event(&group, "Friday Modern");
        held[field] = json!(words);
        let made = harness
            .send(organiser.signed(post("/v1/events", held)))
            .await
            .expect(StatusCode::CREATED);
        assert_eq!(made.body["moderation"], "held", "{field}");
        let path = format!("/v1/events/{}", made.body["event_id"].as_str().unwrap());
        harness
            .send(first.signed(get(&path)))
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
    }

    let event = create(&harness, &organiser, &group).await;
    for player in [&first, &second] {
        harness
            .send(player.signed(put(&format!("{event}/registration"), json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    let held_list = json!({ "list_id": "burn", "version_id": "burn-1",
                            "text": format!("4 Lightning Bolt\n// {HELD_WORD}") });
    harness
        .send(first.signed(put(&format!("{event}/registration/list"), held_list)))
        .await
        .expect(StatusCode::NO_CONTENT);
    let own = harness
        .send(first.signed(get(&event)))
        .await
        .expect(StatusCode::OK)
        .body["registration"]
        .clone();
    assert_eq!(own["list_moderation"], "held");
    assert!(own["list_text"].is_string(), "its player reads it");
    let registrations = harness
        .send(organiser.signed(get(&format!("{event}/registrations"))))
        .await
        .expect(StatusCode::OK);
    let submitted = registrations.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|registration| registration["user_id"] == json!(first.user))
        .unwrap()
        .clone();
    assert_eq!(
        (&submitted["list_text"], &submitted["list_shown_id"]),
        (&Value::Null, &Value::Null),
        "the organiser waits for a person"
    );

    for step in ["start", "rounds"] {
        harness
            .send(organiser.signed(post(&format!("{event}/{step}"), json!(null))))
            .await;
    }
    let call = harness
        .send(first.signed(post(
            &format!("{event}/judge-calls"),
            json!({ "round": 1, "table_no": 1 }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let resolved = harness
        .send(organiser.signed(put(
            &format!(
                "{event}/judge-calls/{}",
                call.body["call_id"].as_str().unwrap()
            ),
            json!({ "resolution": format!("A {HELD_WORD} ruling") }),
        )))
        .await
        .expect(StatusCode::OK);
    assert_eq!(resolved.body["resolution_moderation"], "held");
    assert!(
        resolved.body["resolution"].is_string(),
        "its judge reads it"
    );
}

#[tokio::test]
async fn an_event_is_refused_words_past_their_limits_or_an_unknown_kind() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let organiser = harness.person().await;
    let group = group_of(&harness, &organiser, &[]).await;
    for (field, value, code) in [
        ("name", json!("x".repeat(201)), "request.field_malformed"),
        ("name", json!("  "), "request.field_malformed"),
        ("format", json!("x".repeat(61)), "request.field_malformed"),
        ("game_id", json!("x".repeat(41)), "request.field_malformed"),
        ("kind", json!("picnic"), "events.kind_unknown"),
        ("swiss_rounds", json!(0), "events.rounds_out_of_range"),
        ("swiss_rounds", json!(21), "events.rounds_out_of_range"),
        ("top_cut", json!(1), "events.cut_out_of_range"),
        ("top_cut", json!(257), "events.cut_out_of_range"),
    ] {
        let mut refused = new_event(&group, "Friday Modern");
        refused[field] = value;
        harness
            .send(organiser.signed(post("/v1/events", refused)))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, code);
    }
}

#[tokio::test]
async fn an_events_plan_is_its_organisers_and_bounds_the_rounds_paired() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let organiser = harness.person().await;
    let (first, second) = (harness.person().await, harness.person().await);
    let group = group_of(&harness, &organiser, &[&first, &second]).await;
    let mut planned = new_event(&group, "Friday Modern");
    planned["swiss_rounds"] = json!(1);
    planned["top_cut"] = json!(8);
    let made = harness
        .send(organiser.signed(post("/v1/events", planned)))
        .await
        .expect(StatusCode::CREATED);
    let event = format!("/v1/events/{}", made.body["event_id"].as_str().unwrap());
    let read = harness
        .send(first.signed(get(&event)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (&read.body["swiss_rounds"], &read.body["top_cut"]),
        (&json!(1), &json!(8)),
        "the group reads the plan"
    );
    let plan = |person: &Person, plan: Value| {
        harness.send(person.signed(put(&format!("{event}/plan"), plan)))
    };
    plan(&first, json!({ "swiss_rounds": 2 }))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");

    running(&harness, &organiser, &event, [&first, &second]).await;
    let result = json!({ "first_wins": 2, "second_wins": 0 });
    harness
        .send(organiser.signed(put(&format!("{event}/rounds/1/tables/1/result"), result)))
        .await
        .expect(StatusCode::NO_CONTENT);
    let next_round =
        || harness.send(organiser.signed(post(&format!("{event}/rounds"), json!(null))));
    next_round()
        .await
        .refused(StatusCode::CONFLICT, "events.rounds_planned_paired");

    let replanned = plan(&organiser, json!({ "swiss_rounds": 2 }))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (&replanned.body["swiss_rounds"], &replanned.body["top_cut"]),
        (&json!(2), &Value::Null),
        "a plan replaces the one before"
    );
    next_round().await.expect(StatusCode::CREATED);
    plan(&organiser, json!({ "swiss_rounds": 1, "top_cut": 8 }))
        .await
        .refused(StatusCode::CONFLICT, "events.rounds_paired");

    harness
        .send(organiser.signed(post(&format!("{event}/finish"), json!(null))))
        .await
        .expect(StatusCode::OK);
    plan(&organiser, json!({ "swiss_rounds": 3 }))
        .await
        .refused(StatusCode::CONFLICT, "events.done");
}

#[tokio::test]
async fn events_are_listed_a_page_at_a_time() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let organiser = harness.person().await;
    let group = group_of(&harness, &organiser, &[]).await;
    let made = [
        create(&harness, &organiser, &group).await,
        create(&harness, &organiser, &group).await,
    ];
    let first = harness
        .send(organiser.signed(get("/v1/events?page_size=1")))
        .await
        .expect(StatusCode::OK);
    let token = first.body["next_page_token"].as_str().unwrap();
    let second = harness
        .send(organiser.signed(get(&format!("/v1/events?page_size=1&page_token={token}"))))
        .await
        .expect(StatusCode::OK);
    let listed: Vec<String> = [ids(&first.body), ids(&second.body)]
        .concat()
        .iter()
        .map(|id| format!("/v1/events/{}", id.as_str().unwrap()))
        .collect();
    assert_eq!(listed, made);
}

#[tokio::test]
async fn an_event_made_again_with_its_key_is_made_once() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let organiser = harness.person().await;
    let group = group_of(&harness, &organiser, &[]).await;
    let made = |name: &str| {
        let call = post("/v1/events", new_event(&group, name)).header("idempotency-key", "event-1");
        harness.send(organiser.signed(call))
    };
    let first = made("Friday Modern").await.expect(StatusCode::CREATED);
    let again = made("Friday Modern").await.expect(StatusCode::CREATED);
    assert_eq!(first.body["event_id"], again.body["event_id"]);
    made("Saturday Modern").await.refused(
        StatusCode::UNPROCESSABLE_ENTITY,
        "request.idempotency_key_reused",
    );
    let listed = harness
        .send(organiser.signed(get("/v1/events")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(ids(&listed.body).len(), 1);
}

#[tokio::test]
async fn a_judge_the_organiser_appoints_reads_and_resolves_that_events_calls_alone() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (organiser, judge, first, second, outsider) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    let group = group_of(&harness, &organiser, &[&judge, &first, &second]).await;
    let event = create(&harness, &organiser, &group).await;
    let other_event = create(&harness, &organiser, &group).await;
    let appoint = |event: &str, person: &Person| {
        put(&format!("{event}/judges/{}", person.user.0), json!(null))
    };

    harness
        .send(judge.signed(appoint(&event, &judge)))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    harness
        .send(organiser.signed(appoint(&event, &outsider)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(organiser.signed(appoint(&event, &judge)))
        .await
        .expect(StatusCode::NO_CONTENT);
    let judges = harness
        .send(judge.signed(get(&format!("{event}/judges"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(judges.body[0]["user_id"], json!(judge.user));
    harness
        .send(first.signed(get(&format!("{event}/judges"))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");

    running(&harness, &organiser, &event, [&first, &second]).await;
    running(&harness, &organiser, &other_event, [&first, &second]).await;
    let registrations = harness
        .send(judge.signed(get(&format!("{event}/registrations"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        registrations.body["items"].as_array().unwrap().len(),
        2,
        "a judge reads the registrations, as the organiser does"
    );
    harness
        .send(judge.signed(get(&format!("{other_event}/registrations"))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    let call = harness
        .send(first.signed(post(
            &format!("{event}/judge-calls"),
            json!({ "round": 1, "table_no": 1 }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let told: Vec<Value> = notices(&harness, &judge)
        .await
        .iter()
        .map(|notice| notice["kind"].clone())
        .collect();
    assert!(told.contains(&json!("events.judge_called")), "{told:?}");
    let listed = harness
        .send(judge.signed(get(&format!("{event}/judge-calls"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(listed.body["items"][0]["call_id"], call.body["call_id"]);
    let other_call = harness
        .send(first.signed(post(
            &format!("{other_event}/judge-calls"),
            json!({ "round": 1, "table_no": 1 }),
        )))
        .await
        .expect(StatusCode::CREATED);
    harness
        .send(judge.signed(get(&format!("{other_event}/judge-calls"))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    let ruling = json!({ "resolution": "No penalty." });
    harness
        .send(judge.signed(put(
            &format!(
                "{other_event}/judge-calls/{}",
                other_call.body["call_id"].as_str().unwrap()
            ),
            ruling.clone(),
        )))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    let resolved = harness
        .send(judge.signed(put(
            &format!(
                "{event}/judge-calls/{}",
                call.body["call_id"].as_str().unwrap()
            ),
            ruling,
        )))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (
            resolved.body["resolved_by"].clone(),
            resolved.body["resolution"].clone()
        ),
        (json!(judge.user), json!("No penalty."))
    );

    harness
        .send(organiser.signed(delete(&format!("{event}/judges/{}", judge.user.0))))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(judge.signed(get(&format!("{event}/judge-calls"))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
}

/// The entries of a person's access log that a judge wrote.
async fn judge_reads(harness: &Harness, person: &Person) -> Vec<Value> {
    let log = harness
        .send(person.signed(get("/v1/accounts/access-log")))
        .await
        .expect(StatusCode::OK);
    log.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["actor"] == "judge")
        .cloned()
        .collect()
}

#[tokio::test]
async fn a_judge_reads_the_tables_and_standings_writes_no_result_and_each_list_read_is_logged() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (organiser, judge, first, second) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    let group = group_of(&harness, &organiser, &[&judge, &first, &second]).await;
    let event = create(&harness, &organiser, &group).await;
    harness
        .send(organiser.signed(put(
            &format!("{event}/judges/{}", judge.user.0),
            json!(null),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    for player in [&first, &second] {
        harness
            .send(player.signed(put(&format!("{event}/registration"), json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    let shared = json!({ "list_id": "burn", "version_id": "burn-1", "text": "4 Lightning Bolt" });
    harness
        .send(first.signed(put(&format!("{event}/registration/list"), shared)))
        .await
        .expect(StatusCode::NO_CONTENT);
    started(&harness, &organiser, &event).await;

    let round = harness
        .send(judge.signed(get(&format!("{event}/rounds/1"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        round.body["tables"].as_array().unwrap().len(),
        1,
        "{}",
        round.body
    );
    harness
        .send(judge.signed(put(
            &format!("{event}/rounds/1/tables/1/result"),
            json!({ "first_wins": 2, "second_wins": 0 }),
        )))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let standings = harness
        .send(judge.signed(get(&format!("{event}/standings"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(standings.body["standings"].as_array().unwrap().len(), 2);

    harness
        .send(organiser.signed(get(&format!("{event}/registrations"))))
        .await
        .expect(StatusCode::OK);
    assert!(
        judge_reads(&harness, &first).await.is_empty(),
        "the organiser's reading is not a judge's"
    );
    harness
        .send(judge.signed(get(&format!("{event}/registrations"))))
        .await
        .expect(StatusCode::OK);
    let logged = judge_reads(&harness, &first).await;
    assert_eq!(
        logged
            .iter()
            .map(|entry| entry["actor_id"].clone())
            .collect::<Vec<_>>(),
        [json!(judge.user)],
        "the player whose list the judge read is told who read it: {logged:?}"
    );
    assert!(
        judge_reads(&harness, &second).await.is_empty(),
        "a player who submitted no list has nothing read"
    );
}

#[tokio::test]
async fn an_organiser_enters_a_player_with_no_account_who_is_paired_and_named_in_the_standings() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (organiser, member) = (harness.person().await, harness.person().await);
    let group = group_of(&harness, &organiser, &[&member]).await;
    let event = create(&harness, &organiser, &group).await;
    let entries = format!("{event}/registrations");
    let entry = |name: &str, text: &str| json!({ "player_name": name, "text": text });

    harness
        .send(member.signed(post(&entries, entry("Sam Rivera", "4 Lightning Bolt"))))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    for (sent, code) in [
        (
            entry("Sam\nRivera", "4 Lightning Bolt"),
            "request.field_malformed",
        ),
        (entry("", "4 Lightning Bolt"), "request.field_malformed"),
        (
            entry("Sam Rivera", "# only a comment"),
            "events.list_malformed",
        ),
    ] {
        harness
            .send(organiser.signed(post(&entries, sent)))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, code);
    }
    let entered = harness
        .send(organiser.signed(post(&entries, entry("Sam Rivera", "4 Lightning Bolt"))))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(
        (
            entered.body["player_name"].as_str(),
            entered.body["list_text"].as_str(),
            entered.body["deleted"].as_bool()
        ),
        (Some("Sam Rivera"), Some("4 Lightning Bolt"), Some(false)),
        "{}",
        entered.body
    );
    let sam = entered.body["user_id"].as_str().unwrap().to_owned();
    let mistaken = harness
        .send(organiser.signed(post(&entries, entry("Sam Rivers", "4 Lightning Bolt"))))
        .await
        .expect(StatusCode::CREATED);
    let mistaken = mistaken.body["user_id"].as_str().unwrap().to_owned();
    harness
        .send(organiser.signed(delete(&format!("{event}/entries/{}", member.user.0))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(organiser.signed(delete(&format!("{event}/entries/{mistaken}"))))
        .await
        .expect(StatusCode::NO_CONTENT);

    harness
        .send(member.signed(put(&format!("{event}/registration"), json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    started(&harness, &organiser, &event).await;
    harness
        .send(organiser.signed(post(&entries, entry("Late Player", "4 Lightning Bolt"))))
        .await
        .refused(StatusCode::CONFLICT, "events.registration_closed");
    harness
        .send(organiser.signed(delete(&format!("{event}/entries/{sam}"))))
        .await
        .refused(StatusCode::CONFLICT, "events.registration_closed");

    let round = harness
        .send(member.signed(get(&format!("{event}/rounds/1"))))
        .await
        .expect(StatusCode::OK);
    let seated = [
        &round.body["tables"][0]["first_id"],
        &round.body["tables"][0]["second_id"],
    ];
    assert!(seated.contains(&&json!(sam)), "{}", round.body);
    let standings = harness
        .send(member.signed(get(&format!("{event}/standings"))))
        .await
        .expect(StatusCode::OK);
    let named: Vec<(Value, Value)> = standings.body["standings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|standing| (standing["user_id"].clone(), standing["player_name"].clone()))
        .collect();
    assert!(
        named.contains(&(json!(sam), json!("Sam Rivera"))),
        "{named:?}"
    );
    assert!(
        named.contains(&(json!(member.user), Value::Null)),
        "{named:?}"
    );
}

#[tokio::test]
async fn a_player_who_erases_their_account_after_the_event_started_stays_a_deleted_player() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (organiser, leaving, staying) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    let group = group_of(&harness, &organiser, &[&leaving, &staying]).await;
    let event = create(&harness, &organiser, &group).await;
    let upcoming = create(&harness, &organiser, &group).await;
    for player in [&leaving, &staying] {
        harness
            .send(player.signed(put(&format!("{event}/registration"), json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    let shared = json!({ "list_id": "burn", "version_id": "burn-1", "text": "4 Lightning Bolt" });
    harness
        .send(leaving.signed(put(&format!("{event}/registration/list"), shared)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(leaving.signed(put(&format!("{upcoming}/registration"), json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    started(&harness, &organiser, &event).await;
    let round = harness
        .send(leaving.signed(get(&format!("{event}/rounds/1"))))
        .await
        .expect(StatusCode::OK);
    let seat = &round.body["tables"][0];
    let (first, second) = (&seat["first_id"], &seat["second_id"]);
    let result = if *first == json!(leaving.user) {
        json!({ "first_wins": 2, "second_wins": 0 })
    } else {
        json!({ "first_wins": 0, "second_wins": 2 })
    };
    assert!(
        [first, second].contains(&&json!(leaving.user)),
        "{}",
        round.body
    );
    harness
        .send(leaving.signed(put(&format!("{event}/rounds/1/tables/1/result"), result)))
        .await
        .expect(StatusCode::NO_CONTENT);

    harness
        .send(leaving.signed(post(
            "/v1/accounts/erasure",
            json!({ "email": leaving.email }),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);

    let standings = harness
        .send(staying.signed(get(&format!("{event}/standings"))))
        .await
        .expect(StatusCode::OK);
    let best = &standings.body["standings"][0];
    assert_eq!(
        (
            best["deleted"].as_bool(),
            best["points"].as_i64(),
            best["player_name"].clone()
        ),
        (Some(true), Some(3), Value::Null),
        "the deleted player keeps the place they won: {}",
        standings.body
    );
    assert_ne!(
        best["user_id"],
        json!(leaving.user),
        "under an id of the event's own"
    );
    assert_eq!(
        standings.body["standings"][1]["user_id"],
        json!(staying.user)
    );
    let registrations = harness
        .send(organiser.signed(get(&format!("{event}/registrations"))))
        .await
        .expect(StatusCode::OK);
    let deleted = registrations.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|registration| registration["deleted"] == json!(true))
        .expect("the deleted player stays registered");
    assert_eq!(
        (
            deleted["user_id"].clone(),
            deleted["list_text"].clone(),
            deleted["list_id"].clone()
        ),
        (best["user_id"].clone(), Value::Null, Value::Null),
        "nothing of the list they submitted is kept"
    );
    let upcoming_registrations = harness
        .send(organiser.signed(get(&format!("{upcoming}/registrations"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        upcoming_registrations.body["items"],
        json!([]),
        "an event that has not started loses the registration"
    );
    let mut admin = harness.database.admin().await;
    let event_id: uuid::Uuid = event.trim_start_matches("/v1/events/").parse().unwrap();
    let kept: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events.registrations \
         WHERE user_id = $1 OR (event_id = $2 AND list_text IS NOT NULL)",
    )
    .bind(leaving.user.0)
    .bind(event_id)
    .fetch_one(&mut admin)
    .await
    .unwrap();
    let seated: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM events.pairings WHERE $1 IN (first_id, second_id, reported_by)",
    )
    .bind(leaving.user.0)
    .fetch_one(&mut admin)
    .await
    .unwrap();
    assert_eq!((kept, seated), (0, 0));
}

/// The names of the events heard.
fn names(heard: &[Heard]) -> Vec<&str> {
    heard.iter().map(|event| event.name.as_str()).collect()
}

#[tokio::test]
async fn an_events_page_hears_each_change_it_may_read_and_on_return_what_it_missed() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (organiser, first, second, member) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    let group = group_of(&harness, &organiser, &[&first, &second, &member]).await;
    let event = create(&harness, &organiser, &group).await;
    let stream = format!("{event}/stream");
    let follow = |person: &Person, last: Option<&str>| {
        let call = person.signed(get(&stream));
        let call = match last {
            Some(last) => call.header("last-event-id", last),
            None => call,
        };
        harness.open(call)
    };

    let opened = follow(&first, None).await;
    assert_eq!(opened.status(), StatusCode::OK);
    assert_eq!(opened.headers()["content-type"], "text/event-stream");
    let mut playing = opened.into_body();
    let ready = hear(&mut playing, 1).await.remove(0);
    assert_eq!(ready.name, "ready");

    running(&harness, &organiser, &event, [&first, &second]).await;
    harness
        .send(second.signed(post(
            &format!("{event}/judge-calls"),
            json!({ "round": 1, "table_no": 1 }),
        )))
        .await
        .expect(StatusCode::CREATED);
    harness
        .send(first.signed(put(
            &format!("{event}/rounds/1/tables/1/result"),
            json!({ "first_wins": 2, "second_wins": 1 }),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    let heard = hear(&mut playing, 5).await;
    assert_eq!(
        names(&heard),
        ["registration", "registration", "event", "pairing", "result"],
        "a player hears of the tables and not of the judge calls"
    );
    assert_eq!(
        (heard[3].data.as_str(), heard[4].data.as_str()),
        (r#"{"round":1}"#, r#"{"round":1,"table_no":1}"#)
    );
    let numbers: Vec<i64> = heard
        .iter()
        .map(|event| event.id.parse().unwrap())
        .collect();
    assert!(numbers.is_sorted(), "{numbers:?}");

    let mut watching = follow(&member, Some(&ready.id)).await.into_body();
    assert_eq!(
        names(&hear(&mut watching, 4).await),
        ["ready", "registration", "registration", "event"],
        "a member who does not play hears what they missed of the event alone"
    );
    let mut organising = follow(&organiser, Some(&heard[0].id)).await.into_body();
    assert_eq!(
        names(&hear(&mut organising, 6).await),
        [
            "ready",
            "registration",
            "event",
            "pairing",
            "judge_call",
            "result"
        ],
        "the organiser hears everything after the change it last heard"
    );
    harness
        .send(
            first
                .signed(get(&stream))
                .header("last-event-id", "the start"),
        )
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
}

#[tokio::test]
async fn an_event_is_liked_and_commented_on_by_its_group_alone() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (organiser, member, outsider) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    let group = group_of(&harness, &organiser, &[&member]).await;
    let event = create(&harness, &organiser, &group).await;
    let id = event.rsplit('/').next().unwrap();
    let likes = format!("/v1/social/likes/events.event/{id}");
    let comments = format!("/v1/social/comments?kind=events.event&target_id={id}");

    harness
        .send(member.signed(put(&likes, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let read = harness
        .send(organiser.signed(get(&likes)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body, json!({ "count": 1, "liked": false }));
    harness
        .send(member.signed(post(
            "/v1/social/comments",
            json!({ "kind": "events.event", "target_id": id, "body": "See you there." }),
        )))
        .await
        .expect(StatusCode::CREATED);
    let said = harness
        .send(organiser.signed(get(&comments)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(said.body["items"][0]["body"], "See you there.");

    for call in [
        put(&likes, json!(null)),
        get(&likes),
        get(&comments),
        post(
            "/v1/social/comments",
            json!({ "kind": "events.event", "target_id": id, "body": "Hello." }),
        ),
    ] {
        harness
            .send(outsider.signed(call))
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
    }
    for call in [get(&likes), get(&comments)] {
        harness
            .send(Person::stranger().anonymous(call))
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
    }
}

#[tokio::test]
async fn every_event_route_is_refused_signed_out_and_finds_nothing_for_another_account() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (organiser, player, outsider) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    let group = group_of(&harness, &organiser, &[&player]).await;
    let event = create(&harness, &organiser, &group).await;
    let call = format!("{event}/judge-calls/{}", uuid::Uuid::now_v7());
    let judge = format!("{event}/judges/{}", player.user.0);
    let routes = || {
        [
            get(&event),
            get(&format!("{event}/stream")),
            put(&format!("{event}/plan"), json!({ "swiss_rounds": 3 })),
            post(&format!("{event}/start"), json!(null)),
            post(&format!("{event}/finish"), json!(null)),
            put(&format!("{event}/registration"), json!(null)),
            delete(&format!("{event}/registration")),
            put(
                &format!("{event}/registration/list"),
                json!({ "list_id": "a", "version_id": "b", "text": "4 Lightning Bolt" }),
            ),
            get(&format!("{event}/registrations")),
            post(
                &format!("{event}/registrations"),
                json!({ "player_name": "Sam Rivera", "text": "4 Lightning Bolt" }),
            ),
            delete(&format!("{event}/entries/{}", uuid::Uuid::now_v7())),
            get(&format!("{event}/judges")),
            put(&judge, json!(null)),
            delete(&judge),
            post(&format!("{event}/rounds"), json!(null)),
            get(&format!("{event}/rounds/1")),
            put(
                &format!("{event}/rounds/1/tables/1/result"),
                json!({ "first_wins": 2, "second_wins": 0 }),
            ),
            get(&format!("{event}/standings")),
            get(&format!("{event}/judge-calls")),
            post(
                &format!("{event}/judge-calls"),
                json!({ "round": 1, "table_no": 1 }),
            ),
            put(&call, json!({ "resolution": "No penalty." })),
        ]
    };
    for route in routes() {
        harness
            .send(outsider.anonymous(route))
            .await
            .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    }
    for route in routes() {
        harness
            .send(outsider.signed(route))
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
    }
}
