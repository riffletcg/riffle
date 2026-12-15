//! Search: the core's search language over the release being served, and the index of what
//! people have made public.

use axum::http::{StatusCode, header};
use riffle_service_catalog::RELEASE_HEADER;
use riffle_service_kernel::{Moderated, SpaceId};
use riffle_service_lists::LIST;
use riffle_service_testing::release;
use serde_json::{Value, json};

use crate::catalog::loaded;
use crate::harness::{HELD_WORD, Harness, Person, Reply, delete, get, put};
use crate::lists::save_list;
use crate::moderation::{decide, queued_where};
use crate::sync::{change, push};

async fn search(harness: &Harness, path: &str) -> Reply {
    harness.send(Person::stranger().anonymous(get(path))).await
}

fn ids(page: &Value, field: &str) -> Vec<String> {
    let items = page["items"].as_array().expect("a page has items");
    items
        .iter()
        .map(|item| item[field].as_str().expect("an id").to_owned())
        .collect()
}

#[tokio::test]
async fn an_item_search_finds_what_the_expression_names_in_name_order() {
    let Some((harness, _store)) = loaded("search_items", 1).await else {
        return;
    };
    let found = search(&harness, "/v1/search/mtg/items?q=t:creature+c:g")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(found["release"], release::version(0).as_str());
    assert_eq!(found["total"], 2);
    assert_eq!(
        found["items"],
        json!([
            {
                "item_id": "birds-of-paradise", "name": "Birds of Paradise", "mana_cost": "{G}",
                "type": "Creature — Bird", "sets": ["LEA", "M10"], "prices": {},
            },
            {
                "item_id": "llanowar-elves", "name": "Llanowar Elves", "mana_cost": "{G}",
                "type": "Creature — Elf Druid", "sets": ["LEA", "M10"], "prices": {},
            },
        ])
    );
    let named = search(&harness, "/v1/search/mtg/items?q=bolt")
        .await
        .expect(StatusCode::OK)
        .body;
    let lowest = release::price(
        release::PLAIN,
        &release::product("m10", "lightning-bolt"),
        0,
    );
    assert_eq!(
        named["items"],
        json!([{
            "item_id": "lightning-bolt", "name": "Lightning Bolt", "mana_cost": "{R}",
            "type": "Instant", "sets": ["2XM", "LEA", "M10"], "prices": { "usd": lowest },
        }]),
        "a hit gives the lowest price of the printings matched as the release writes it"
    );
    let in_one_set = search(&harness, "/v1/search/mtg/items?q=llanowar+s:m10")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(
        in_one_set["items"][0]["sets"],
        json!(["M10"]),
        "a hit names only the sets of the printings matched"
    );
    let rare = search(&harness, "/v1/search/mtg/items?q=r%3E%3Drare+mv%3E%3D5")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(ids(&rare, "item_id"), ["shivan-dragon"]);
}

#[tokio::test]
async fn names_that_start_with_the_name_searched_for_come_before_the_rest() {
    let Some((harness, _store)) = loaded("search_relevance", 1).await else {
        return;
    };
    let found = search(&harness, "/v1/search/mtg/items?q=l")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(
        ids(&found, "item_id"),
        [
            "lightning-bolt",
            "llanowar-elves",
            "ancestral-recall",
            "black-lotus",
            "counterspell",
            "dark-ritual",
            "serra-angel",
            "sol-ring",
        ]
    );
    let exact = search(&harness, "/v1/search/mtg/items?q=sol+ring")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(ids(&exact, "item_id"), ["sol-ring"]);
}

#[tokio::test]
async fn an_item_search_names_its_release_and_is_not_sent_again_to_a_client_that_has_it() {
    let Some((harness, _store)) = loaded("search_release", 1).await else {
        return;
    };
    let path = "/v1/search/mtg/items?q=t:creature";
    let version = release::version(0);
    let tag = format!("\"{version}\"");
    let answer = search(&harness, path).await.expect(StatusCode::OK);
    assert_eq!(answer.headers[RELEASE_HEADER], version.as_str());
    assert_eq!(answer.headers[header::ETAG], tag.as_str());
    let again = Person::stranger()
        .anonymous(get(path))
        .header("if-none-match", &tag);
    let unchanged = harness.send(again).await.expect(StatusCode::NOT_MODIFIED);
    assert_eq!(unchanged.headers[RELEASE_HEADER], version.as_str());
}

#[tokio::test]
async fn an_expression_that_would_cost_too_much_is_refused_before_it_runs() {
    let Some(harness) = Harness::alone("search_costly").await else {
        return;
    };
    // One comparison more than the most, refused before the release is read, though none is
    // loaded.
    let most = riffle_service_search::QUERY_COST_MOST;
    let terms = vec!["o:a"; most as usize + 1].join("+");
    let refused = search(&harness, &format!("/v1/search/mtg/items?q={terms}"))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "search.query_too_costly");
    assert_eq!(refused.body["params"]["cost"], most + 1);
    assert_eq!(refused.body["params"]["cost_most"], most);
}

#[tokio::test]
async fn an_item_search_that_matches_nothing_is_an_empty_page() {
    let Some((harness, _store)) = loaded("search_none", 1).await else {
        return;
    };
    let none = search(&harness, "/v1/search/mtg/items?q=t:planeswalker")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(none["total"], 0);
    assert_eq!(none["items"], json!([]));
    assert!(none.get("next_page_token").is_none());
}

#[tokio::test]
async fn an_item_search_comes_a_page_at_a_time() {
    let Some((harness, _store)) = loaded("search_pages", 1).await else {
        return;
    };
    let mut seen = Vec::new();
    let mut path = "/v1/search/mtg/items?q=mv%3C%3D1&page_size=3".to_owned();
    loop {
        let page = search(&harness, &path).await.expect(StatusCode::OK).body;
        assert_eq!(page["total"], 8);
        seen.extend(ids(&page, "item_id"));
        match page["next_page_token"].as_str() {
            Some(token) => {
                path = format!("/v1/search/mtg/items?q=mv%3C%3D1&page_size=3&page_token={token}")
            }
            None => break,
        }
    }
    assert_eq!(
        seen,
        [
            "ancestral-recall",
            "birds-of-paradise",
            "black-lotus",
            "dark-ritual",
            "giant-growth",
            "lightning-bolt",
            "llanowar-elves",
            "sol-ring",
        ],
        "every hit once, in the order of their names"
    );
    search(
        &harness,
        "/v1/search/mtg/items?q=mv%3C%3D1&page_token=bm9wZQ",
    )
    .await
    .refused(
        StatusCode::UNPROCESSABLE_ENTITY,
        "request.page_token_invalid",
    );
}

#[tokio::test]
async fn a_search_that_cannot_be_read_is_refused_with_what_the_core_found() {
    let Some((harness, _store)) = loaded("search_refused", 1).await else {
        return;
    };
    let unknown = search(&harness, "/v1/search/mtg/items?q=flavor:dragons")
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "search.query_invalid");
    assert_eq!(unknown.body["errors"][0]["code"], "query.unknown_field");
    assert_eq!(unknown.body["errors"][0]["params"]["field"], "flavor");
    let unclosed = search(&harness, "/v1/search/mtg/items?q=(t:instant").await;
    assert_eq!(
        unclosed
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "search.query_invalid")
            .body["errors"][0]["code"],
        "query.unclosed_group"
    );
    let game = search(&harness, "/v1/search/nogame/items?q=bolt").await;
    assert_eq!(
        game.refused(StatusCode::UNPROCESSABLE_ENTITY, "search.query_invalid")
            .body["errors"][0]["code"],
        "query.unknown_game"
    );

    let too_long = format!(
        "/v1/search/mtg/items?q={}",
        "a".repeat(riffle_service_search::QUERY_LENGTH_MOST + 1)
    );
    for path in ["/v1/search/mtg/items?q=+", too_long.as_str()] {
        let refused = search(&harness, path)
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
        assert_eq!(refused.body["params"]["field"], "q");
        assert_eq!(refused.body["params"]["length_most"], 500);
    }
    search(&harness, "/v1/search/mtg/items")
        .await
        .refused(StatusCode::BAD_REQUEST, "request.query_malformed");
}

#[tokio::test]
async fn an_item_search_before_any_release_says_none_is_loaded() {
    let Some(harness) = Harness::alone("search_unloaded").await else {
        return;
    };
    search(&harness, "/v1/search/mtg/items?q=bolt")
        .await
        .refused(StatusCode::SERVICE_UNAVAILABLE, "catalog.no_release");
}

async fn profile(harness: &Harness, person: &Person, handle: &str, name: &str, public: bool) {
    let body = json!({ "handle": handle, "display_name": name, "bio": "Plays cube on Fridays.", "public": public });
    harness
        .send(person.signed(put("/v1/social/profile", body)))
        .await
        .expect(StatusCode::OK);
}

#[tokio::test]
async fn public_search_finds_public_profiles_and_never_private_ones() {
    let Some(harness) = Harness::alone("search_public").await else {
        return;
    };
    let (open, closed, other) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    profile(&harness, &open, "openplayer", "Zanzibar Open", true).await;
    profile(&harness, &closed, "closedplayer", "Zanzibar Closed", false).await;
    profile(&harness, &other, "otherplayer", "Zanzibar Other", true).await;
    harness.deliver().await;

    let found = search(&harness, "/v1/search/public?q=zanzibar")
        .await
        .expect(StatusCode::OK)
        .body;
    let mut users: Vec<String> = ids(&found, "user_id");
    users.sort();
    let mut expected = vec![open.user.to_string(), other.user.to_string()];
    expected.sort();
    assert_eq!(users, expected);
    assert!(
        found["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|hit| hit["kind"] == "social.profile" && hit["handle"].is_string())
    );

    let first = search(&harness, "/v1/search/public?q=zanzibar&page_size=1")
        .await
        .expect(StatusCode::OK)
        .body;
    let token = first["next_page_token"].as_str().expect("a second page");
    let second = search(
        &harness,
        &format!("/v1/search/public?q=zanzibar&page_size=1&page_token={token}"),
    )
    .await
    .body;
    assert_eq!(
        ids(&first, "user_id").len() + ids(&second, "user_id").len(),
        2
    );
    assert_ne!(ids(&first, "user_id"), ids(&second, "user_id"));
    assert!(second.get("next_page_token").is_none());

    profile(&harness, &open, "openplayer", "Zanzibar Open", false).await;
    harness.deliver().await;
    let after = search(&harness, "/v1/search/public?q=open")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(
        after["items"],
        json!([]),
        "a profile made private leaves the index"
    );

    search(&harness, "/v1/search/public?q=")
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
    search(&harness, "/v1/search/public?q=zanzibar&page_token=nope")
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "request.page_token_invalid",
        );
}

/// Change the list `burn` in its owner's space to these fields.
async fn update_list(harness: &Harness, owner: &Person, version: u32, fields: Value) {
    let mut updated = change(owner, "lists", "burn", "update", Some(fields));
    updated["base_version"] = json!(version);
    let answers = push(harness, owner, &[updated]).await;
    assert_eq!(answers[0]["kind"], "accepted", "{answers:?}");
}

#[tokio::test]
async fn a_public_list_is_found_until_it_is_made_private_or_its_owner_stops_sharing_it() {
    let Some(harness) = Harness::alone("search_lists").await else {
        return;
    };
    let owner = harness.person().await;
    let answers = save_list(&harness, &owner, json!({ "visibility": "public" })).await;
    assert!(
        answers.iter().all(|answer| answer["kind"] == "accepted"),
        "{answers:?}"
    );
    harness.deliver().await;
    let found = search(&harness, "/v1/search/public?q=burn")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(found["items"][0]["kind"], "lists.list");
    assert_eq!(found["items"][0]["row_id"], "burn");
    assert_eq!(found["items"][0]["title"], "Burn");
    assert_eq!(
        found["items"][0]["user_id"],
        SpaceId::from(owner.user).to_string()
    );
    assert_eq!(
        found["items"][0]["handle"],
        Value::Null,
        "an owner without a public profile is not named"
    );
    let modern = search(&harness, "/v1/search/public?q=modern")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(
        ids(&modern, "row_id"),
        ["burn"],
        "the format is searched too"
    );
    let lotus = search(&harness, "/v1/search/public?q=lotus").await.body;
    assert_eq!(ids(&lotus, "row_id"), ["burn"], "and the cards in it");

    profile(&harness, &owner, "redplayer", "Red Player", true).await;
    let version = json!({ "list_id": "burn", "name": "Burn", "game": "mtg", "text": "4 Lava Spike\n", "saved_at": "2026-12-03T10:00:00Z" });
    let saved = push(
        &harness,
        &owner,
        &[change(
            &owner,
            "list_versions",
            "burn-2",
            "new_version",
            Some(version),
        )],
    )
    .await;
    assert_eq!(saved[0]["kind"], "accepted", "{saved:?}");
    harness.deliver().await;
    let spike = search(&harness, "/v1/search/public?q=spike").await.body;
    assert_eq!(
        ids(&spike, "row_id"),
        ["burn"],
        "its latest version's cards"
    );
    assert_eq!(spike["items"][0]["handle"], "redplayer");
    let lotus = search(&harness, "/v1/search/public?q=lotus").await.body;
    assert_eq!(lotus["items"], json!([]), "not an older version's");
    let reader = harness.person().await;
    let block = format!("/v1/moderation/blocks/{}", owner.user.0);
    harness
        .send(reader.signed(put(&block, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let unseen = harness
        .send(reader.signed(get("/v1/search/public?q=spike")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        unseen.body["items"],
        json!([]),
        "nothing of someone the reader blocked"
    );

    let mut fields = json!({ "name": "Burn", "game": "mtg", "kind": "deck", "format": "modern" });
    fields["visibility"] = json!("private");
    update_list(&harness, &owner, 1, fields.clone()).await;
    harness.deliver().await;
    let gone = search(&harness, "/v1/search/public?q=burn")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(
        gone["items"],
        json!([]),
        "a list made private leaves the index"
    );

    fields["visibility"] = json!("public");
    update_list(&harness, &owner, 2, fields).await;
    harness.deliver().await;
    let back = search(&harness, "/v1/search/public?q=burn").await.body;
    assert_eq!(ids(&back, "row_id"), ["burn"]);
    harness
        .send(owner.signed(delete("/v1/accounts/consents/server_readable:lists")))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness.deliver().await;
    let unread = search(&harness, "/v1/search/public?q=burn").await.body;
    assert_eq!(
        unread["items"],
        json!([]),
        "a list the service may no longer read leaves the index"
    );
}

#[tokio::test]
async fn a_public_list_moderation_holds_or_hides_is_out_of_the_index_until_it_is_shown() {
    let Some(harness) = Harness::alone("search_held").await else {
        return;
    };
    let owner = harness.person().await;
    let name = format!("Burn {HELD_WORD}");
    let answers = save_list(
        &harness,
        &owner,
        json!({ "visibility": "public", "name": name }),
    )
    .await;
    assert!(
        answers.iter().all(|answer| answer["kind"] == "accepted"),
        "{answers:?}"
    );
    let found = async || {
        harness.deliver().await;
        let page = search(&harness, "/v1/search/public?q=burn")
            .await
            .expect(StatusCode::OK)
            .body;
        ids(&page, "row_id")
    };
    assert!(found().await.is_empty(), "a held list is not found");

    let staff = harness.staff().await;
    let entry = queued_where(&harness, &staff, |entry| entry["text"] == name.as_str())
        .await
        .expect("the held list waits for a person");
    decide(&harness, &staff, &entry, "approve").await;
    assert_eq!(found().await, ["burn"], "an approved list is found");

    let shown_id = entry["target_id"].as_str().unwrap().parse().unwrap();
    harness.service.lists.hide(LIST, shown_id).await.unwrap();
    assert!(found().await.is_empty(), "a hidden list leaves the index");
    harness.service.lists.restore(LIST, shown_id).await.unwrap();
    assert_eq!(found().await, ["burn"], "a list shown again is found again");
}
