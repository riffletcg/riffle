//! The consented feed: rows a person chose to share with Riffle's database, one kind of data
//! at a time, served without their name to the platform's token alone, each in its published
//! schema.

use std::time::Duration;

use axum::http::StatusCode;
use riffle_service_consented::pseudonym;
use riffle_service_kernel::SpaceId;
use riffle_service_testing::service_root;
use serde_json::{Value, json};

use crate::harness::{FEED_READER, Harness, Person, delete, get, post, put};
use crate::lists::{collaborating, path, save_list};
use crate::play::open;
use crate::sync::change;

/// Let a person share one kind of data.
async fn share(harness: &Harness, person: &Person, switch: &str) {
    let consent =
        json!({ "purpose": format!("share_with_riffle:{switch}"), "text_version": "2026-12" });
    harness
        .send(person.signed(post("/v1/accounts/consents", consent)))
        .await
        .expect(StatusCode::OK);
}

/// Every row of an area's feed, read a page at a time with the platform's token.
async fn feed(harness: &Harness, area: &str) -> Vec<Value> {
    let mut rows = Vec::new();
    let mut path = format!("/v1/{area}/consented?page_size=100");
    loop {
        let page = harness
            .send(Person::stranger().bearing(FEED_READER, get(&path)))
            .await
            .expect(StatusCode::OK);
        rows.extend(page.body["items"].as_array().unwrap().iter().cloned());
        match page.body["next_page_token"].as_str() {
            Some(token) => path = format!("/v1/{area}/consented?page_size=100&page_token={token}"),
            None => return rows,
        }
    }
}

/// Every row of an area's feed, once a person's row is among them.
///
/// A row is served only once every transaction older than the one that wrote it has ended,
/// anywhere on the server, so a row written a moment ago can wait on another test's
/// migrations. This waits for exactly that: the person's row written, and every transaction
/// older than its writer ended.
async fn feed_with(harness: &Harness, area: &str, person: &Person) -> Vec<Value> {
    let contributor = pseudonym(b"feed-secret", person.user);
    let mut admin = harness.database.admin().await;
    let servable = format!(
        "SELECT coalesce(max(written_by) < pg_snapshot_xmin(pg_current_snapshot()), false) \
         FROM {area}.consented_rows WHERE contributor = $1"
    );
    let waited = tokio::time::timeout(Duration::from_secs(120), async {
        while !sqlx::query_scalar::<_, bool>(sqlx::AssertSqlSafe(servable.clone()))
            .bind(&contributor)
            .fetch_one(&mut admin)
            .await
            .expect("the feed's table can be read")
        {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await;
    assert!(
        waited.is_ok(),
        "no row of the person's could be served from the {area} feed"
    );
    let rows = feed(harness, area).await;
    assert!(
        rows.iter()
            .any(|row| row["contributor"] == contributor.as_str()),
        "a row every older transaction has passed is served"
    );
    rows
}

/// A published schema of the feed, as a validator.
fn schema(name: &str) -> jsonschema::Validator {
    let path = service_root().join(format!("contracts/consented/{name}.schema.json"));
    let text = std::fs::read_to_string(&path).expect("the schema is published");
    jsonschema::validator_for(&serde_json::from_str(&text).unwrap()).expect("the schema is one")
}

/// Fail unless a row and its fields follow the published schemas.
#[track_caller]
fn follows_its_schema(row: &Value) {
    let kind = row["kind"].as_str().unwrap();
    for (validator, value) in [(schema("row"), row), (schema(kind), &row["fields"])] {
        let errors: Vec<String> = validator
            .iter_errors(value)
            .map(|error| error.to_string())
            .collect();
        assert!(errors.is_empty(), "{kind}: {errors:?} in {value}");
    }
}

#[tokio::test]
async fn a_list_is_shared_without_its_owners_name_only_once_they_turn_its_switch_on() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (sharer, keeper) = (harness.person().await, harness.person().await);
    share(&harness, &sharer, "lists").await;
    share(&harness, &keeper, "match_results").await;
    // The keeper saves first, so once the sharer's row is served, theirs would be too.
    for person in [&keeper, &sharer] {
        save_list(&harness, person, json!({ "visibility": "private" })).await;
    }
    let shared = |person: &Person| {
        let contributor = pseudonym(b"feed-secret", person.user);
        move |row: &&Value| row["contributor"] == contributor.as_str()
    };
    let rows = feed_with(&harness, "lists", &sharer).await;
    let mine: Vec<&Value> = rows.iter().filter(shared(&sharer)).collect();
    assert_eq!(mine.len(), 1, "one saved version, one row");
    assert_eq!(mine[0]["kind"], "list");
    assert_eq!(mine[0]["text_version"], "2026-12");
    assert_eq!(mine[0]["fields"]["entries"][0]["name"], "Lightning Bolt");
    follows_its_schema(mine[0]);
    let text = mine[0].to_string();
    assert!(
        !text.contains(&sharer.user.0.to_string()) && !text.contains("burn"),
        "the row names neither its owner nor their list"
    );
    assert_eq!(
        rows.iter().filter(shared(&keeper)).count(),
        0,
        "sharing results shares no lists"
    );
}

#[tokio::test]
async fn a_result_is_shared_by_the_player_who_turned_results_on() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let player = harness.person().await;
    share(&harness, &player, "match_results").await;
    let table = open(
        &harness,
        &player,
        json!({ "game_id": "mtg", "kind": "match", "seats": 2 }),
    )
    .await;
    harness
        .send(player.signed(put(
            &format!("/v1/play/tables/{table}/result"),
            json!({ "result": "win", "games_won": 2, "games_lost": 0 }),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    let contributor = pseudonym(b"feed-secret", player.user);
    let rows = feed_with(&harness, "play", &player).await;
    let row = rows
        .iter()
        .find(|row| row["contributor"] == contributor.as_str())
        .expect("the result is shared");
    assert_eq!(row["fields"]["result"], "win");
    follows_its_schema(row);
}

#[tokio::test]
async fn the_feed_is_read_with_the_platforms_token_and_nothing_else() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    for area in ["lists", "play"] {
        let path = format!("/v1/{area}/consented");
        harness
            .send(person.signed(get(&path)))
            .await
            .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
        harness
            .send(Person::stranger().bearing("rff-guessed", get(&path)))
            .await
            .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    }
}

#[tokio::test]
async fn a_copy_that_keeps_no_feed_says_so() {
    let Some(harness) = Harness::with(|config| config.consented = None).await else {
        return;
    };
    harness
        .send(Person::stranger().bearing(FEED_READER, get("/v1/lists/consented")))
        .await
        .refused(StatusCode::SERVICE_UNAVAILABLE, "consented.feed_off");
}

#[tokio::test]
async fn a_row_waits_for_every_transaction_older_than_it_and_is_served_once_they_end() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let sharer = harness.person().await;
    share(&harness, &sharer, "lists").await;
    // A long transaction anywhere on the database, once it has written, holds the feed back.
    let mut long = harness.database.admin().await;
    sqlx::query("BEGIN").execute(&mut long).await.unwrap();
    sqlx::query("SELECT pg_current_xact_id()")
        .execute(&mut long)
        .await
        .unwrap();
    save_list(&harness, &sharer, json!({ "visibility": "private" })).await;
    let contributor = pseudonym(b"feed-secret", sharer.user);
    let rows = feed(&harness, "lists").await;
    assert!(
        !rows
            .iter()
            .any(|row| row["contributor"] == contributor.as_str()),
        "a row is served before a transaction older than it ended"
    );
    sqlx::query("COMMIT").execute(&mut long).await.unwrap();
    feed_with(&harness, "lists", &sharer).await;
}

/// How many rows of a person's an area's feed holds.
async fn rows_of(harness: &Harness, area: &str, person: &Person) -> i64 {
    let mut admin = harness.database.admin().await;
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM {area}.consented_rows WHERE contributor = $1"
    )))
    .bind(pseudonym(b"feed-secret", person.user))
    .fetch_one(&mut admin)
    .await
    .expect("the feed's table can be read")
}

#[tokio::test]
async fn stopping_sharing_deletes_what_was_shared_and_only_that_persons() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (leaver, stayer) = (harness.person().await, harness.person().await);
    for person in [&leaver, &stayer] {
        share(&harness, person, "lists").await;
        save_list(&harness, person, json!({ "visibility": "private" })).await;
    }
    assert_eq!(rows_of(&harness, "lists", &leaver).await, 1);
    harness
        .send(leaver.signed(delete("/v1/accounts/consents/share_with_riffle:lists")))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness.deliver().await;
    assert_eq!(
        rows_of(&harness, "lists", &leaver).await,
        0,
        "what was shared goes when sharing stops"
    );
    assert_eq!(
        rows_of(&harness, "lists", &stayer).await,
        1,
        "no one else's goes"
    );
}

#[tokio::test]
async fn erasing_an_account_deletes_what_it_shared() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let player = harness.person().await;
    share(&harness, &player, "lists").await;
    share(&harness, &player, "match_results").await;
    save_list(&harness, &player, json!({ "visibility": "private" })).await;
    let table = open(
        &harness,
        &player,
        json!({ "game_id": "mtg", "kind": "match", "seats": 2 }),
    )
    .await;
    harness
        .send(player.signed(put(
            &format!("/v1/play/tables/{table}/result"),
            json!({ "result": "win", "games_won": 2, "games_lost": 0 }),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    for area in ["lists", "play"] {
        assert_eq!(rows_of(&harness, area, &player).await, 1, "{area}");
    }
    harness
        .service
        .accounts
        .erase_account(player.user)
        .await
        .expect("the account is erased");
    for area in ["lists", "play"] {
        assert_eq!(rows_of(&harness, area, &player).await, 0, "{area}");
    }
}

#[tokio::test]
async fn a_version_an_editor_saves_is_shared_by_the_owners_switch_and_never_the_editors() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, editor) = collaborating(&harness).await;
    share(&harness, &editor, "lists").await;
    let save = |number: u32| {
        let mut version = change(
            &owner,
            "list_versions",
            &format!("burn-{number}"),
            "new_version",
            Some(
                json!({ "list_id": "burn", "name": "Burn", "game": "mtg", "text": "4 Lightning Bolt\n" }),
            ),
        );
        version["space_id"] = json!(SpaceId::from(owner.user).to_string());
        editor.signed(post(
            &format!("{}/versions", path(&owner)),
            json!({ "change": version }),
        ))
    };
    let saved = harness.send(save(2)).await.expect(StatusCode::OK);
    assert_eq!(saved.body["answer"]["kind"], "accepted", "{}", saved.body);
    assert_eq!(
        rows_of(&harness, "lists", &editor).await,
        0,
        "the editor's switch shares nothing of another's list"
    );
    assert_eq!(rows_of(&harness, "lists", &owner).await, 0);

    share(&harness, &owner, "lists").await;
    let saved = harness.send(save(3)).await.expect(StatusCode::OK);
    assert_eq!(saved.body["answer"]["kind"], "accepted", "{}", saved.body);
    assert_eq!(
        rows_of(&harness, "lists", &owner).await,
        1,
        "the owner's switch shares the owner's list, under the owner's name"
    );
    assert_eq!(rows_of(&harness, "lists", &editor).await, 0);
}
