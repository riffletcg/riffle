//! The metagame: events and the lists placed in them, each with its archetype, from the
//! release being served.

use axum::http::{StatusCode, header};
use riffle_service_testing::release;
use serde_json::{Value, json};

use crate::harness::{Harness, Person, delete, get, post, put};
use crate::market::loaded;
use crate::moderation::notices;
use crate::social::{handle_of, public_person, write_profile};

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
    let archetypes: Vec<&Value> = event["lists"]
        .as_array()
        .unwrap()
        .iter()
        .map(|list| &list["archetype"])
        .collect();
    assert_eq!(
        archetypes,
        [&Value::from("Burn"), &Value::Null],
        "a list carries its archetype where the release labels it with one"
    );

    let list = read(&harness, "/v1/metagame/games/mtg/lists/list-1").await;
    assert_eq!(list["entries"][0]["name"], "Lightning Bolt");
    assert_eq!(list["entries"][0]["qty"], 4);
    assert_eq!(list["list"]["archetype"], "Burn");

    let player = read(&harness, "/v1/metagame/games/mtg/players/p-second").await;
    assert_eq!(player["lists"][0]["list_id"], "list-2");
    assert_eq!(player["lists"][0]["archetype"], Value::Null);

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

const EVENT: &str = "/v1/metagame/games/mtg/events/event-1";

/// The handle shown beside each list of the first event, in the order they placed.
async fn handles(harness: &Harness) -> Vec<Value> {
    let event = read(harness, EVENT).await;
    let lists = event["lists"].as_array().unwrap();
    lists.iter().map(|list| list["handle"].clone()).collect()
}

/// The profile the winner's handle links to, on the event's list and on their player page.
async fn linked(harness: &Harness) -> Value {
    let event = read(harness, EVENT).await;
    let player = read(harness, "/v1/metagame/games/mtg/players/p-first").await;
    assert_eq!(player["profile"], event["lists"][0]["profile"]);
    player["profile"].clone()
}

const PAGE: &str = "https://melee.gg/Profile/Index/SamRivera";

/// Claim the winner's handle for someone, and put the claim's code on the handle's page.
async fn claim(harness: &Harness, person: &Person) -> String {
    let claimed = harness
        .send(person.signed(post(
            "/v1/accounts/handles",
            json!({ "source": "melee", "handle": "SamRivera" }),
        )))
        .await
        .expect(StatusCode::CREATED);
    harness
        .pages
        .write(PAGE, claimed.body["proof"].as_str().unwrap());
    claimed.body["claim_id"].as_str().unwrap().to_owned()
}

/// Have the service verify someone's claim.
async fn verify(harness: &Harness, person: &Person, claim_id: &str) {
    harness
        .send(person.signed(post(
            &format!("/v1/accounts/handles/{claim_id}/verification"),
            json!(null),
        )))
        .await
        .expect(StatusCode::OK);
}

#[tokio::test]
async fn a_players_handle_is_shown_where_nothing_hides_it_and_links_to_its_verified_claimant() {
    let Some((harness, _store)) = loaded("metagame_handles", 1).await else {
        return;
    };
    assert_eq!(
        handles(&harness).await,
        [Value::Null, Value::Null],
        "no handle is shown before the players release loads"
    );
    let players = release::players(
        &release::version(0),
        &[
            ("p-first", "melee", "SamRivera", true),
            ("p-second", "mtgo", "QuietOne", false),
        ],
        &[
            (
                "melee",
                true,
                "https://melee.gg/Profile/Index/{handle}",
                "Melee",
                &["mtg", "fab"],
            ),
            ("mtgo", false, "", "Magic Online", &["mtg"]),
        ],
    )
    .await;
    harness
        .service
        .accounts
        .load_players(&release::bucket(&players), None)
        .await
        .expect("the players release loads");
    assert_eq!(handles(&harness).await, [json!("SamRivera"), Value::Null]);
    let player = read(&harness, "/v1/metagame/games/mtg/players/p-first").await;
    assert_eq!(player["handle"], "SamRivera");
    assert_eq!(linked(&harness).await, Value::Null);
    let shown = harness
        .send(Person::stranger().anonymous(get(EVENT)))
        .await
        .expect(StatusCode::OK);

    let person = harness.person().await;
    let claim_id = claim(&harness, &person).await;
    let hidden = harness
        .send(Person::stranger().anonymous(get(EVENT)).header(
            "if-none-match",
            shown.headers[header::ETAG].to_str().unwrap(),
        ))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        hidden.body["lists"][0]["handle"],
        Value::Null,
        "a claim hides the handle at once, even from a cache that kept the page"
    );
    verify(&harness, &person, &claim_id).await;
    assert_eq!(
        handles(&harness).await,
        [json!("SamRivera"), Value::Null],
        "a verified claim shows it again"
    );
    assert_eq!(
        linked(&harness).await,
        Value::Null,
        "with no public profile"
    );
    write_profile(&harness, &person, true, "")
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        linked(&harness).await,
        json!(handle_of(&person)),
        "a verified claim links the handle to its claimant's public profile"
    );

    let blocker = harness.person().await;
    harness
        .send(blocker.signed(put(
            &format!("/v1/moderation/blocks/{}", person.user.0),
            json!(null),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    let seen = harness
        .send(blocker.signed(get(EVENT)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(seen.body["lists"][0]["handle"], "SamRivera");
    assert_eq!(
        seen.body["lists"][0]["profile"],
        Value::Null,
        "a block hides the link to the claimant's profile"
    );
    assert_eq!(seen.headers[header::CACHE_CONTROL], "no-store");
    assert!(!seen.headers.contains_key(header::ETAG));

    let other = public_person(&harness).await;
    let taken = claim(&harness, &other).await;
    assert_eq!(linked(&harness).await, json!(handle_of(&person)));
    verify(&harness, &other, &taken).await;
    assert_eq!(
        linked(&harness).await,
        json!(handle_of(&other)),
        "the latest verified claim decides for the handle"
    );
    let taken_from = |told: Vec<Value>| {
        told.iter()
            .filter(|notice| notice["kind"] == "accounts.handle_taken")
            .map(|notice| notice["payload"].clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        taken_from(notices(&harness, &person).await),
        [json!({ "source": "melee", "handle": "SamRivera" })],
        "the user whose claim was taken is told"
    );
    assert_eq!(
        taken_from(notices(&harness, &other).await),
        Vec::<Value>::new()
    );
    let theirs = harness
        .send(person.signed(get("/v1/accounts/handles")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(theirs.body[0]["state"], "hidden");

    for (someone, dropped) in [(&other, &taken), (&person, &claim_id)] {
        harness
            .send(someone.signed(delete(&format!("/v1/accounts/handles/{dropped}"))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    assert_eq!(handles(&harness).await, [json!("SamRivera"), Value::Null]);
    assert_eq!(
        linked(&harness).await,
        Value::Null,
        "a dropped claim drops its link"
    );

    let staff = harness.staff().await;
    harness
        .send(staff.signed(post(
            "/v1/moderation/staff/handles/SamRivera/hide",
            json!(null),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    assert_eq!(
        handles(&harness).await,
        [Value::Null, Value::Null],
        "staff hide it from everyone"
    );
}
