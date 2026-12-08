//! The compatibility adapters at `/compat`, as the service serves them: from the release
//! being served, open to anyone, and held to the catalog's budget. What each answers is
//! checked against its fixture set in the adapters' own crate.

use axum::http::StatusCode;
use riffle_service_catalog::RELEASE_HEADER;
use serde_json::json;

use crate::catalog::loaded;
use crate::harness::{Harness, Person, get};

#[tokio::test]
async fn before_a_release_is_loaded_the_adapters_say_why_they_cannot_answer() {
    let Some(harness) = Harness::alone("compat_unloaded").await else {
        return;
    };
    for path in [
        "/compat/scryfall/cards/named?exact=Lightning%20Bolt",
        "/compat/pokemontcg/v2/cards",
        "/compat/ygoprodeck/api/v7/cardinfo.php",
    ] {
        harness
            .send(Person::stranger().anonymous(get(path)))
            .await
            .refused(StatusCode::SERVICE_UNAVAILABLE, "catalog.no_release");
    }
}

#[tokio::test]
async fn a_program_written_for_scryfall_reads_the_release_in_scryfalls_shape() {
    let Some((harness, _store)) = loaded("compat", 1).await else {
        return;
    };
    let stranger = Person::stranger();
    let card = harness
        .send(stranger.anonymous(get("/compat/scryfall/cards/named?fuzzy=bolt")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(card.body["object"], "card");
    assert_eq!(card.body["oracle_id"], "lightning-bolt");
    assert_eq!(card.body["set"], "2xm");
    assert_eq!(card.body["colors"], json!(["R"]));
    assert!(card.headers.contains_key(RELEASE_HEADER));
    assert!(card.headers.contains_key("ratelimit-remaining"));
    let tag = card.headers["etag"].to_str().unwrap();
    harness
        .send(
            stranger
                .anonymous(get("/compat/scryfall/cards/named?fuzzy=bolt"))
                .header("if-none-match", tag),
        )
        .await
        .expect(StatusCode::NOT_MODIFIED);

    let found = harness
        .send(stranger.anonymous(get(
            "/compat/scryfall/cards/search?q=t%3Ainstant&unique=prints",
        )))
        .await
        .expect(StatusCode::OK);
    assert_eq!(found.body["object"], "list");
    assert!(found.body["total_cards"].as_u64().unwrap() > 1);

    // Pokémon and Yu-Gi-Oh! are not in this release, so their adapters find nothing, each
    // in its own API's way.
    let pokemon = harness
        .send(stranger.anonymous(get("/compat/pokemontcg/v2/cards")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(pokemon.body["totalCount"], 0);
    let yugioh = harness
        .send(stranger.anonymous(get("/compat/ygoprodeck/api/v7/cardinfo.php?fname=dragon")))
        .await
        .expect(StatusCode::BAD_REQUEST);
    assert!(yugioh.body["error"].is_string());
}
