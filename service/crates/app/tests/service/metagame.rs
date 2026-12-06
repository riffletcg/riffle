//! The metagame: events and the lists placed in them, from the release being served.

use axum::http::StatusCode;
use riffle_service_testing::release;
use serde_json::Value;

use crate::harness::{Harness, Person, get};
use crate::market::loaded;

async fn read(harness: &Harness, path: &str) -> Value {
    harness
        .send(Person::stranger().anonymous(get(path)))
        .await
        .expect(StatusCode::OK)
        .body
}

#[tokio::test]
async fn an_events_lists_and_a_players_placings_are_read_from_the_release() {
    let Some((harness, _store)) = loaded("metagame_events", 1).await else {
        return;
    };
    let events = read(&harness, "/v1/metagame/games/mtg/events").await;
    assert_eq!(events["items"][0]["event_id"], "event-1");
    assert_eq!(events["items"][0]["date"], "2026-11-28");

    let event = read(&harness, "/v1/metagame/games/mtg/events/event-1").await;
    assert_eq!(event["release"], release::version(0));
    let ranks: Vec<&Value> = event["lists"]
        .as_array()
        .unwrap()
        .iter()
        .map(|list| &list["rank"])
        .collect();
    assert_eq!(ranks, [1, 2], "the lists come in the order they placed");

    let list = read(&harness, "/v1/metagame/games/mtg/lists/list-1").await;
    assert_eq!(list["entries"][0]["name"], "Lightning Bolt");
    assert_eq!(list["entries"][0]["qty"], 4);

    let player = read(&harness, "/v1/metagame/games/mtg/players/p-second").await;
    assert_eq!(player["lists"][0]["list_id"], "list-2");

    for missing in [
        "/v1/metagame/games/mtg/events/event-9",
        "/v1/metagame/games/mtg/lists/list-9",
        "/v1/metagame/games/mtg/players/p-nobody",
        "/v1/metagame/games/fab/events/event-1",
    ] {
        harness
            .send(Person::stranger().anonymous(get(missing)))
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
    }
}

#[tokio::test]
async fn the_metagame_before_any_release_says_none_is_loaded() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    harness
        .send(Person::stranger().anonymous(get("/v1/metagame/games/mtg/events")))
        .await
        .refused(StatusCode::SERVICE_UNAVAILABLE, "metagame.no_release");
}
