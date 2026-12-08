//! Play: a table seen only by whoever is at it, an invitation that is told and taken up,
//! a draft dealt by the engine to its end with a bot taking a late player's seat, a cube's
//! packs made by its format's recipe, results, and rank readings.

use axum::http::StatusCode;
use riffle_service_idempotency::HEADER;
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
        .send(Person::stranger().anonymous(get(&path)))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    harness
        .send(guest.signed(put(
            &format!("{path}/invitations/{}", stranger.user),
            json!(null),
        )))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");

    harness
        .send(host.signed(put(
            &format!("{path}/invitations/{}", guest.user),
            json!(null),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness.deliver().await;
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
async fn a_write_sent_again_with_its_key_is_done_once() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (host, guest) = (harness.person().await, harness.person().await);
    let body = json!({ "game_id": "mtg", "kind": "match", "seats": 2 });
    let keyed = |key: &str, call| host.signed(call).header(HEADER, key);
    let first = harness
        .send(keyed("table-1", post("/v1/play/tables", body.clone())))
        .await
        .expect(StatusCode::CREATED);
    let again = harness
        .send(keyed("table-1", post("/v1/play/tables", body)))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(first.body, again.body);
    harness
        .send(keyed(
            "table-1",
            post(
                "/v1/play/tables",
                json!({ "game_id": "fab", "kind": "match", "seats": 2 }),
            ),
        ))
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "request.idempotency_key_reused",
        );

    let table = first.body["table_id"].as_str().unwrap();
    let invite = format!("/v1/play/tables/{table}/invitations/{}", guest.user);
    for _v in 0..2 {
        harness
            .send(keyed("invite-1", put(&invite, json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    harness.deliver().await;
    let notices = harness
        .send(guest.signed(get("/v1/notifications")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        notices.body["items"].as_array().unwrap().len(),
        1,
        "told once"
    );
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
    let stranger = harness.person().await;
    harness
        .send(stranger.signed(get(&format!("{path}/draft"))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(Person::stranger().anonymous(post(
            &format!("{path}/draft/picks"),
            json!({ "item": "card-00" }),
        )))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");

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
async fn a_table_whose_numbers_are_out_of_range_is_refused_before_they_are_counted() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let host = harness.person().await;
    let draft = |seats: i64, packs: i64, cards: usize| json!({ "game_id": "mtg", "kind": "draft", "seats": seats, "packs": packs, "cube": cube(cards) });
    let refused = [
        (draft(4, 1 << 30, 12), "play.table_invalid"),
        (draft(-2, 3, 12), "play.table_invalid"),
        (draft(9, 1, 18), "play.table_invalid"),
        (draft(2, 0, 12), "play.table_invalid"),
        (draft(2, 7, 28), "play.table_invalid"),
        (draft(2, 1, 1001), "play.cube_unusable"),
        (
            json!({ "game_id": "mtg", "kind": "sealed", "seats": 2 }),
            "play.table_invalid",
        ),
        (
            json!({ "game_id": "m".repeat(65), "kind": "match", "seats": 2 }),
            "request.field_malformed",
        ),
        (
            json!({ "game_id": "mtg", "kind": "draft", "seats": 2, "cube": ["a", "a", "b", "c", "d", "e"] }),
            "play.cube_unusable",
        ),
    ];
    for (body, code) in refused {
        harness
            .send(host.signed(post("/v1/play/tables", body)))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, code);
    }

    let table = open(
        &harness,
        &host,
        json!({ "game_id": "mtg", "kind": "match", "seats": 2 }),
    )
    .await;
    let result = format!("/v1/play/tables/{table}/result");
    for reported in [
        json!({ "result": "won", "games_won": 2, "games_lost": 0 }),
        json!({ "result": "win", "games_won": -1, "games_lost": 0 }),
        json!({ "result": "win", "games_won": 2, "games_lost": 101 }),
    ] {
        harness
            .send(host.signed(put(&result, reported)))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "play.result_invalid");
    }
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

/// The `packs` part of a format document: packs of two commons and a rare from a cube of
/// `cards`, the rares its last eight cards, with the first common a voucher for a rare.
fn recipe(cards: usize, per_pack: u32) -> Value {
    let commons: Vec<String> = cube(cards - 8);
    let rares: Vec<String> = cube(cards).split_off(cards - 8);
    json!({
        "sheets": [{ "name": "commons", "items": commons }, { "name": "rares", "items": rares }],
        "slots": [
            { "count": per_pack, "sheets": [{ "sheet": "commons", "weight": 1 }] },
            { "count": 1, "sheets": [{ "sheet": "rares", "weight": 1 }] },
        ],
        "vouchers": [{ "item": "card-00", "opens": "rares" }],
    })
}

#[tokio::test]
async fn a_cubes_packs_are_made_by_its_formats_recipe_with_its_vouchers() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let host = harness.person().await;
    let body = json!({ "game_id": "mtg", "kind": "draft", "seats": 2, "packs": 2, "cube": cube(20), "recipe": recipe(20, 2) });
    let table = open(&harness, &host, body).await;
    let path = format!("/v1/play/tables/{table}");
    harness
        .send(host.signed(post(&format!("{path}/start"), json!(null))))
        .await
        .expect(StatusCode::OK);
    let first = harness
        .send(host.signed(get(&format!("{path}/draft"))))
        .await
        .expect(StatusCode::OK);
    let pack = first.body["pack"].as_array().unwrap();
    assert_eq!(pack.len(), 3, "two commons and a rare");
    let rare = pack[2].as_str().unwrap();
    assert!(rare >= "card-12", "the last card is a rare: {rare}");
    assert_eq!(draft_to_the_end(&harness, &host, &path).await, 4);
    let done = harness
        .send(host.signed(get(&format!("{path}/draft"))))
        .await
        .expect(StatusCode::OK);
    assert!(
        !done.body["pool"]
            .as_array()
            .unwrap()
            .contains(&json!("card-00")),
        "a voucher taken is exchanged for a rare"
    );
}

#[tokio::test]
async fn a_recipe_the_engine_cannot_deal_is_refused_with_its_reason() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let host = harness.person().await;
    let refused = [
        (recipe(20, 5), "draft.sheet_short"),
        (recipe(20, 15), "play.pack_too_large"),
        (json!({ "sheets": [] }), "play.recipe_invalid"),
        (
            json!({ "sheets": [{ "name": "all", "where": "t:creature" }], "slots": [] }),
            "play.sheet_by_search",
        ),
    ];
    for (recipe, code) in refused {
        let body = json!({ "game_id": "mtg", "kind": "draft", "seats": 2, "packs": 2, "cube": cube(20), "recipe": recipe });
        harness
            .send(host.signed(post("/v1/play/tables", body)))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, code);
    }
    let body = json!({ "game_id": "mtg", "kind": "draft", "seats": 2, "packs": 2, "cube": cube(20), "recipe": recipe(20, 5) });
    let answer = harness
        .send(host.signed(post("/v1/play/tables", body)))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "draft.sheet_short");
    assert_eq!(answer.body["params"]["sheet"], "commons");
    assert_eq!(answer.body["params"]["needed"], 20);
}

#[tokio::test]
async fn a_kept_pick_the_pack_never_held_is_a_conflict_not_a_question_asked_again() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let host = harness.person().await;
    let body =
        json!({ "game_id": "mtg", "kind": "draft", "seats": 2, "packs": 1, "cube": cube(6) });
    let table = open(&harness, &host, body).await;
    let path = format!("/v1/play/tables/{table}");
    harness
        .send(host.signed(post(&format!("{path}/start"), json!(null))))
        .await
        .expect(StatusCode::OK);
    let draft = harness
        .send(host.signed(get(&format!("{path}/draft"))))
        .await
        .expect(StatusCode::OK);
    let pack: Vec<&str> = (draft.body["pack"].as_array().unwrap().iter())
        .map(|item| item.as_str().unwrap())
        .collect();
    let outside = (0..6)
        .find(|card| !pack.contains(&format!("card-{card:02}").as_str()))
        .unwrap();
    let mut admin = harness.database.admin().await;
    sqlx::query(
        "INSERT INTO play.picks (table_id, seat, round, pick, item) VALUES ($1, 0, 0, 0, $2)",
    )
    .bind(table.parse::<uuid::Uuid>().unwrap())
    .bind(outside)
    .execute(&mut admin)
    .await
    .expect("the database's owner writes a pick");
    harness
        .send(host.signed(get(&format!("{path}/draft"))))
        .await
        .refused(StatusCode::CONFLICT, "play.pick_not_in_pack");
}
