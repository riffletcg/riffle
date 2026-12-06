//! Play: a table seen only by whoever is at it, an invitation that is told and taken up,
//! a draft dealt by the engine to its end with a bot taking a late player's seat, results,
//! and rank readings.

use axum::http::StatusCode;
use serde_json::{Value, json};

use crate::harness::{Harness, Person, get, post, put};
use crate::sync::{change, let_read, push};

/// A cube of `count` made-up cards.
fn cube(count: usize) -> Vec<String> {
    (0..count).map(|card| format!("card-{card:02}")).collect()
}

pub async fn open(harness: &Harness, host: &Person, body: Value) -> String {
    let made = harness
        .send(host.signed(post("/v1/play/tables", body)))
        .await
        .expect(StatusCode::CREATED);
    made.body["table_id"].as_str().expect("an id").to_owned()
}

#[tokio::test]
async fn a_table_is_seen_by_whoever_is_at_it_and_an_invited_person_is_told_and_sits() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (host, guest, stranger) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    let table = open(
        &harness,
        &host,
        json!({ "game_id": "mtg", "kind": "match", "seats": 2 }),
    )
    .await;
    let path = format!("/v1/play/tables/{table}");
    harness
        .send(guest.signed(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");

    harness
        .send(host.signed(put(
            &format!("{path}/invitations/{}", guest.user),
            json!(null),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    let notices = harness
        .send(guest.signed(get("/v1/notifications")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(notices.body["items"][0]["kind"], "play.invited");
    let seated = harness
        .send(guest.signed(post(&format!("{path}/seats"), json!(null))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(seated.body["players"][1]["user_id"], json!(guest.user.0));
    harness
        .send(stranger.signed(post(&format!("{path}/seats"), json!(null))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");

    let result = json!({ "result": "win", "games_won": 2, "games_lost": 1 });
    harness
        .send(guest.signed(put(&format!("{path}/result"), result)))
        .await
        .expect(StatusCode::NO_CONTENT);
    let read = harness
        .send(host.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["results"][0]["result"], "win");
}

#[tokio::test]
async fn a_draft_against_bots_is_dealt_by_the_engine_pick_by_pick_to_its_end() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let host = harness.person().await;
    let body =
        json!({ "game_id": "mtg", "kind": "draft", "seats": 2, "packs": 2, "cube": cube(12) });
    let table = open(&harness, &host, body).await;
    let path = format!("/v1/play/tables/{table}");
    let started = harness
        .send(host.signed(post(&format!("{path}/start"), json!(null))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        started.body["players"][1]["user_id"],
        Value::Null,
        "a bot takes the empty seat"
    );

    assert_eq!(
        draft_to_the_end(&harness, &host, &path).await,
        4,
        "the last card of each pack is taken without asking"
    );
}

/// Pick the first card of every pack a person is handed until the draft is done, and count
/// the picks they made.
async fn draft_to_the_end(harness: &Harness, drafter: &Person, path: &str) -> usize {
    let mut picks = 0;
    loop {
        let draft = harness
            .send(drafter.signed(get(&format!("{path}/draft"))))
            .await
            .expect(StatusCode::OK);
        let Some(pack) = draft.body["pack"].as_array().cloned() else {
            assert_eq!(draft.body["done"], true);
            assert_eq!(
                draft.body["pool"].as_array().map(Vec::len),
                Some(6),
                "three cards a pack, two packs"
            );
            return picks;
        };
        let missing = json!({ "item": "card-99" });
        harness
            .send(drafter.signed(post(&format!("{path}/draft/picks"), missing)))
            .await
            .refused(StatusCode::CONFLICT, "play.not_your_pick");
        harness
            .send(drafter.signed(post(
                &format!("{path}/draft/picks"),
                json!({ "item": pack[0] }),
            )))
            .await
            .expect(StatusCode::OK);
        picks += 1;
    }
}

#[tokio::test]
async fn a_bot_takes_the_seat_of_a_player_who_keeps_the_draft_waiting_past_its_timer() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (host, late) = (harness.person().await, harness.person().await);
    let body = json!({ "game_id": "mtg", "kind": "draft", "seats": 2, "packs": 2, "cube": cube(12), "pick_seconds": 60 });
    let table = open(&harness, &host, body).await;
    let path = format!("/v1/play/tables/{table}");
    harness
        .send(host.signed(put(
            &format!("{path}/invitations/{}", late.user),
            json!(null),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(late.signed(post(&format!("{path}/seats"), json!(null))))
        .await
        .expect(StatusCode::OK);
    harness
        .send(host.signed(post(&format!("{path}/start"), json!(null))))
        .await
        .expect(StatusCode::OK);
    let draft = harness
        .send(host.signed(get(&format!("{path}/draft"))))
        .await
        .expect(StatusCode::OK);
    let pack = draft.body["pack"].as_array().unwrap().clone();
    harness
        .send(host.signed(post(
            &format!("{path}/draft/picks"),
            json!({ "item": pack[0] }),
        )))
        .await
        .expect(StatusCode::OK);
    let waiting = harness
        .send(host.signed(get(&format!("{path}/draft"))))
        .await
        .expect(StatusCode::OK);
    assert!(
        waiting.body["pack"].is_null(),
        "the host waits on the late player's pick"
    );

    // The timer runs out: the start and the pick are made a few minutes old.
    let mut admin = harness.database.admin().await;
    for moved in [
        "UPDATE play.play_tables SET started_at = started_at - interval '5 minutes' WHERE table_id = $1",
        "UPDATE play.picks SET picked_at = picked_at - interval '5 minutes' WHERE table_id = $1",
    ] {
        sqlx::query(moved)
            .bind(table.parse::<uuid::Uuid>().unwrap())
            .execute(&mut admin)
            .await
            .expect("the database's owner moves the clock");
    }
    assert_eq!(
        draft_to_the_end(&harness, &host, &path).await,
        3,
        "the bot keeps the draft moving"
    );
    let read = harness
        .send(host.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    let seat = read.body["players"]
        .as_array()
        .unwrap()
        .iter()
        .find(|player| player["user_id"] == json!(late.user.0))
        .cloned()
        .expect("the late player keeps their seat in the record");
    assert_eq!(seat["dropped"], true);
}

#[tokio::test]
async fn a_draft_timer_below_a_second_is_refused() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let host = harness.person().await;
    let body = json!({ "game_id": "mtg", "kind": "draft", "seats": 2, "packs": 2, "cube": cube(12), "pick_seconds": 0 });
    harness
        .send(host.signed(post("/v1/play/tables", body)))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "play.timer_invalid");
}

#[tokio::test]
async fn the_newest_readable_rank_reading_on_each_ladder_is_shown_to_its_owner() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let player = harness.person().await;
    let other = harness.person().await;
    let_read(&harness, &player, "rank_readings").await;
    let reading = |rank: &str, as_of: &str| json!({ "market": "arena", "ladder": "constructed", "rank": rank, "rating": "1612.5", "as_of": as_of, "source": "companion" });
    let answers = push(
        &harness,
        &player,
        &[
            change(
                &player,
                "rank_readings",
                "r-1",
                "create",
                Some(reading("Gold 2", "2026-11-30T10:00:00Z")),
            ),
            change(
                &player,
                "rank_readings",
                "r-2",
                "create",
                Some(reading("Platinum 4", "2026-12-01T10:00:00Z")),
            ),
            change(&player, "rank_readings", "r-3", "create", None),
        ],
    )
    .await;
    assert!(
        answers.iter().all(|answer| answer["kind"] == "accepted"),
        "{answers:?}"
    );
    let ranks = harness
        .send(player.signed(get("/v1/play/ranks")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(ranks.body.as_array().unwrap().len(), 1, "{}", ranks.body);
    assert_eq!(ranks.body[0]["rank"], "Platinum 4");
    assert_eq!(
        ranks.body[0]["rating"], "1612.500",
        "a rating is written out at its scale"
    );
    let theirs = harness
        .send(other.signed(get("/v1/play/ranks")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(theirs.body, json!([]));
}

#[tokio::test]
async fn a_cube_too_small_for_its_pod_is_refused() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let host = harness.person().await;
    let body =
        json!({ "game_id": "mtg", "kind": "draft", "seats": 8, "packs": 3, "cube": cube(10) });
    harness
        .send(host.signed(post("/v1/play/tables", body)))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "play.cube_unusable");
}
