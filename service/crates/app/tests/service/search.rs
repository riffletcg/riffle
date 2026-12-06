//! Search: the core's search language over the release being served, and the index of what
//! people have made public.

use axum::http::StatusCode;
use riffle_service_testing::release;
use serde_json::{Value, json};

use crate::catalog::loaded;
use crate::harness::{Harness, Person, Reply, get, put};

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
async fn an_item_search_finds_what_the_expression_names_in_id_order() {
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
            { "item_id": "birds-of-paradise", "name": "Birds of Paradise" },
            { "item_id": "llanowar-elves", "name": "Llanowar Elves" },
        ])
    );
    let named = search(&harness, "/v1/search/mtg/items?q=bolt")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(ids(&named, "item_id"), ["lightning-bolt"]);
    let rare = search(&harness, "/v1/search/mtg/items?q=r%3E%3Drare+mv%3E%3D5")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(ids(&rare, "item_id"), ["shivan-dragon"]);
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
    let mut sorted = seen.clone();
    sorted.sort();
    assert_eq!(seen.len(), 8);
    assert_eq!(seen, sorted);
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
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "search.query_invalid");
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
            .all(|hit| hit["kind"] == "social.profile")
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
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "search.query_invalid");
    search(&harness, "/v1/search/public?q=zanzibar&page_token=nope")
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "request.page_token_invalid",
        );
}
