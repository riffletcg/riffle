//! The catalog: the release being served, which anyone may read, and how a release is
//! loaded, checked, swapped in, and dropped.

use std::sync::Arc;

use axum::http::{StatusCode, header};
use object_store::ObjectStoreExt;
use object_store::memory::InMemory;
use object_store::path::Path;
use riffle_service_catalog::RELEASE_HEADER;
use riffle_service_releases::Bucket;
use riffle_service_releases::signing::StandIn;
use riffle_service_testing::release::{self, ADDED, GAME};
use serde_json::{Value, json};

use crate::harness::{Harness, Person, get};

/// A service over a database of its own, with a store of `versions` versions of the made-up
/// release and the first of them loaded.
pub async fn loaded(name: &str, versions: usize) -> Option<(Harness, Arc<InMemory>)> {
    loaded_with(name, versions, |_| {}).await
}

/// The same, with the configuration changed.
pub async fn loaded_with(
    name: &str,
    versions: usize,
    change: impl FnOnce(&mut riffle_service::Config),
) -> Option<(Harness, Arc<InMemory>)> {
    loaded_from(name, release::releases(versions).await, change).await
}

/// A service over a database of its own, with a store's first version loaded and the
/// configuration changed.
pub async fn loaded_from(
    name: &str,
    store: Arc<InMemory>,
    change: impl FnOnce(&mut riffle_service::Config),
) -> Option<(Harness, Arc<InMemory>)> {
    let harness = Harness::alone_with(name, change).await?;
    harness
        .service
        .catalog
        .load(&release::bucket(&store), Some(&release::version(0)))
        .await
        .expect("the fixture loads");
    Some((harness, store))
}

async fn read(harness: &Harness, path: &str) -> crate::harness::Reply {
    harness.send(Person::stranger().anonymous(get(path))).await
}

fn ids(list: &Value, field: &str) -> Vec<String> {
    let items = list.as_array().expect("a list");
    items
        .iter()
        .map(|item| item[field].as_str().expect("an id").to_owned())
        .collect()
}

#[tokio::test]
async fn before_a_release_is_loaded_the_service_is_not_ready_and_the_catalog_says_why() {
    let Some(harness) = Harness::alone("unloaded").await else {
        return;
    };
    let waiting = read(&harness, "/v1/ready")
        .await
        .refused(StatusCode::SERVICE_UNAVAILABLE, "service.not_ready");
    assert_eq!(waiting.body["params"]["waiting_for"], "release");
    read(&harness, "/v1/catalog/games")
        .await
        .refused(StatusCode::SERVICE_UNAVAILABLE, "catalog.no_release");
    read(&harness, "/v1/catalog/release")
        .await
        .refused(StatusCode::SERVICE_UNAVAILABLE, "catalog.no_release");

    let store = release::releases(1).await;
    let loaded = harness
        .service
        .catalog
        .load(&release::bucket(&store), None)
        .await
        .expect("the latest version loads");
    assert_eq!(loaded[0].release, release::version(0));
    assert_eq!(loaded[0].rows["items"], 13);
    assert!(loaded[0].dropped.is_empty());
    assert_eq!(
        loaded
            .iter()
            .map(|loaded| loaded.dataset.as_str())
            .collect::<Vec<_>>(),
        ["catalog", "search"],
        "the catalog and its search are loaded together"
    );
    assert_eq!(
        read(&harness, "/v1/ready")
            .await
            .expect(StatusCode::OK)
            .body,
        json!({ "status": "ok" })
    );
}

#[tokio::test]
async fn the_release_names_its_terms_and_every_answer_names_the_release() {
    let Some((harness, _store)) = loaded("terms", 1).await else {
        return;
    };
    let version = release::version(0);
    let answer = read(&harness, "/v1/catalog/release")
        .await
        .expect(StatusCode::OK);
    assert_eq!(answer.body["release"], version.as_str());
    assert_eq!(answer.body["created"], "2026-12-01T06:00:00Z");
    assert_eq!(answer.body["license"]["id"], "CC-BY-4.0");
    assert_eq!(
        answer.body["attributions"]["fixture"],
        "Made up for the service's tests."
    );
    assert_eq!(
        answer.body["permissions"]["fixture"],
        json!(["release", "show"])
    );
    assert_eq!(answer.headers[RELEASE_HEADER], version.as_str());
    assert_eq!(
        answer.headers[header::ETAG],
        format!("\"{version}\"").as_str()
    );
    assert_eq!(answer.headers[header::CACHE_CONTROL], "public, max-age=300");
}

#[tokio::test]
async fn a_client_that_has_the_release_is_answered_not_modified() {
    let Some((harness, _store)) = loaded("conditional", 1).await else {
        return;
    };
    let tag = format!("\"{}\"", release::version(0));
    for path in [
        "/v1/catalog/release",
        "/v1/catalog/games",
        "/v1/catalog/games/mtg/items/lightning-bolt",
    ] {
        let call = Person::stranger()
            .anonymous(get(path))
            .header("if-none-match", &tag);
        let answer = harness.send(call).await.expect(StatusCode::NOT_MODIFIED);
        assert_eq!(answer.headers[header::ETAG], tag.as_str(), "{path}");
        let stale = Person::stranger()
            .anonymous(get(path))
            .header("if-none-match", "\"1.20200101.0\"");
        harness.send(stale).await.expect(StatusCode::OK);
    }
}

#[tokio::test]
async fn the_games_and_a_games_sets_are_listed_newest_set_first() {
    let Some((harness, _store)) = loaded("sets", 1).await else {
        return;
    };
    let games = read(&harness, "/v1/catalog/games")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(
        games,
        json!([{
            "game_id": GAME,
            "name": "Magic: The Gathering",
            "components": ["card"],
            "markets": ["paper", "mtgo"],
            "finishes": ["nonfoil", "foil"],
        }])
    );
    let sets = read(&harness, "/v1/catalog/games/mtg/sets")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(ids(&sets, "set_id"), ["2xm", "m10", "mir", "lea"]);
    assert_eq!(sets[3]["released_at"], "1993-08-05");
    assert_eq!(sets[3]["code"], "LEA");
    // A set's card count is copied from the release, and is empty where it has no printings.
    assert_eq!(sets[3]["card_count"], 12);
    assert_eq!(sets[1]["card_count"], 6);
    assert_eq!(sets[2]["card_count"], Value::Null);
    let none = read(&harness, "/v1/catalog/games/nogame/sets")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(none, json!([]));
}

#[tokio::test]
async fn a_sets_printings_come_a_page_at_a_time_in_collector_order() {
    let Some((harness, _store)) = loaded("printings", 1).await else {
        return;
    };
    let mut seen = Vec::new();
    let mut path = "/v1/catalog/games/mtg/sets/lea/printings?page_size=5".to_owned();
    let mut pages = 0;
    loop {
        let page = read(&harness, &path).await.expect(StatusCode::OK).body;
        seen.extend(ids(&page["items"], "collector_number"));
        pages += 1;
        match page["next_page_token"].as_str() {
            Some(token) => {
                path = format!(
                    "/v1/catalog/games/mtg/sets/lea/printings?page_size=5&page_token={token}"
                )
            }
            None => break,
        }
    }
    assert_eq!(pages, 3);
    let expected: Vec<String> = (1..=12).map(|number| format!("{number:03}")).collect();
    assert_eq!(seen, expected);

    let first = read(
        &harness,
        "/v1/catalog/games/mtg/sets/lea/printings?page_size=1",
    )
    .await
    .body;
    assert_eq!(first["items"][0]["product_id"], "lea-ancestral-recall");
    assert_eq!(first["items"][0]["finishes"], json!(["nonfoil"]));
    assert_eq!(first["items"][0]["illustration_id"], Value::Null);

    read(
        &harness,
        "/v1/catalog/games/mtg/sets/lea/printings?page_token=not-a-token",
    )
    .await
    .refused(
        StatusCode::UNPROCESSABLE_ENTITY,
        "request.page_token_invalid",
    );
    read(
        &harness,
        "/v1/catalog/games/mtg/sets/lea/printings?page_size=many",
    )
    .await
    .refused(StatusCode::BAD_REQUEST, "request.query_malformed");
}

#[tokio::test]
async fn an_item_comes_with_its_printings_rulings_and_legality_in_each_format() {
    let Some((harness, _store)) = loaded("item", 1).await else {
        return;
    };
    let bolt = read(&harness, "/v1/catalog/games/mtg/items/lightning-bolt")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(bolt["name"], "Lightning Bolt");
    assert_eq!(bolt["collectible"], true);
    assert_eq!(bolt["merged_into"], Value::Null);
    assert_eq!(
        ids(&bolt["printings"], "product_id"),
        [
            "2xm-lightning-bolt",
            "lea-lightning-bolt",
            "m10-lightning-bolt"
        ]
    );
    assert_eq!(
        ids(&bolt["rulings"], "published_at"),
        ["2004-10-04", "2021-04-16"]
    );
    assert_eq!(
        bolt["legalities"],
        json!([
            { "format": "modern", "market": "paper", "status": "legal" },
            { "format": "vintage", "market": "paper", "status": "legal" },
        ])
    );

    let merged = read(&harness, "/v1/catalog/games/mtg/items/lightning-bolt-alpha")
        .await
        .expect(StatusCode::OK)
        .body;
    assert_eq!(merged["merged_into"], "lightning-bolt");
    assert_eq!(merged["collectible"], false);
    assert_eq!(merged["printings"], json!([]));
}

#[tokio::test]
async fn an_item_or_game_the_release_does_not_have_is_not_found() {
    let Some((harness, _store)) = loaded("missing", 1).await else {
        return;
    };
    for path in [
        "/v1/catalog/games/mtg/items/no-such-card",
        "/v1/catalog/games/nogame/items/lightning-bolt",
        &format!("/v1/catalog/games/mtg/items/{ADDED}"),
        "/v1/catalog/nothing-here",
    ] {
        read(&harness, path)
            .await
            .refused(StatusCode::NOT_FOUND, "request.not_found");
    }
}

/// Change one stored file, through the function given, and give it back.
async fn change(store: &InMemory, path: &str, edit: impl FnOnce(Vec<u8>) -> Vec<u8>) {
    let location = Path::from(path);
    let bytes = store
        .get(&location)
        .await
        .unwrap()
        .bytes()
        .await
        .unwrap()
        .to_vec();
    store.put(&location, edit(bytes).into()).await.unwrap();
}

/// Change one table's entry in a version's manifest, signed again as a publish step would.
async fn change_manifest(store: &InMemory, version: &str, table: &str, field: &str, by: i64) {
    release::change_manifest(store, "catalog", version, |manifest| {
        let tables = manifest["tables"].as_array_mut().unwrap();
        let entry = tables
            .iter_mut()
            .find(|entry| entry["table"] == table)
            .unwrap();
        entry[field] = json!(entry[field].as_i64().unwrap() + by);
    })
    .await;
}

#[tokio::test]
async fn a_release_whose_files_are_not_the_manifests_is_refused_and_nothing_changes() {
    let Some((harness, store)) = loaded("refused", 2).await else {
        return;
    };
    let next = release::version(1);
    let items = release::table_path(&next, "items");
    let catalog = &harness.service.catalog;

    change(&store, &items, |mut bytes| {
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xff;
        bytes
    })
    .await;
    assert_eq!(
        catalog
            .load(&release::bucket(&store), Some(&next))
            .await
            .unwrap_err()
            .code,
        "request.failed"
    );

    let fresh = release::releases(2).await;
    for (table, field) in [("printings", "bytes"), ("rulings", "rows")] {
        change_manifest(&fresh, &next, table, field, 1).await;
        assert!(
            catalog
                .load(&release::bucket(&fresh), Some(&next))
                .await
                .is_err(),
            "a wrong {field} in {table} is refused"
        );
        change_manifest(&fresh, &next, table, field, -1).await;
    }
    for unlisted in ["1.20991231.0", "not-a-version"] {
        assert!(
            catalog
                .load(&release::bucket(&fresh), Some(unlisted))
                .await
                .is_err(),
            "{unlisted} is refused"
        );
    }

    assert_eq!(
        catalog.current().await.unwrap().as_deref(),
        Some(release::version(0).as_str())
    );
    let answer = read(&harness, "/v1/catalog/release")
        .await
        .expect(StatusCode::OK);
    assert_eq!(answer.body["release"], release::version(0).as_str());
    read(&harness, &format!("/v1/catalog/games/mtg/items/{ADDED}"))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");

    let loaded = catalog
        .load(&release::bucket(&fresh), Some(&next))
        .await
        .expect("the untouched version loads after the refusals");
    assert_eq!(loaded[0].rows["rulings"], 3);
}

#[tokio::test]
async fn a_release_not_signed_by_the_release_workflow_or_past_its_index_is_refused() {
    let Some((harness, _store)) = loaded("unsigned", 1).await else {
        return;
    };
    let catalog = &harness.service.catalog;
    let next = release::version(1);

    let store = release::releases(2).await;
    let forger = Bucket {
        verifier: Arc::new(StandIn::new(b"another signer")),
        ..release::bucket(&store)
    };
    assert!(
        catalog.load(&forger, Some(&next)).await.is_err(),
        "an index another signer signed is refused"
    );

    change(&store, "index.json", |mut bytes| {
        bytes.push(b'\n');
        bytes
    })
    .await;
    assert!(
        catalog
            .load(&release::bucket(&store), Some(&next))
            .await
            .is_err(),
        "an index changed after it was signed is refused"
    );

    let store = release::releases(2).await;
    release::change_index(&*store, |index| {
        index["expires"] = json!("2026-12-01T06:00:00Z")
    })
    .await;
    assert!(
        catalog
            .load(&release::bucket(&store), Some(&next))
            .await
            .is_err(),
        "an expired index is refused"
    );

    let store = release::releases(2).await;
    let manifest = format!("catalog/{next}/manifest.json");
    change(&store, &manifest, |mut bytes| {
        bytes.push(b'\n');
        bytes
    })
    .await;
    assert!(
        catalog
            .load(&release::bucket(&store), Some(&next))
            .await
            .is_err(),
        "a manifest whose digest is not the index's is refused"
    );

    let store = release::releases(2).await;
    let sums = format!("catalog/{next}/SHA256SUMS");
    release::put_signed(
        &*store,
        &sums,
        format!(
            "{}  tables/items/game_id=mtg/part-0.parquet\n",
            "0".repeat(64)
        )
        .into_bytes(),
    )
    .await;
    assert!(
        catalog
            .load(&release::bucket(&store), Some(&next))
            .await
            .is_err(),
        "checksums that disagree with the manifest are refused"
    );

    assert_eq!(
        catalog.current().await.unwrap().as_deref(),
        Some(release::version(0).as_str()),
        "nothing changes"
    );
}

#[tokio::test]
async fn an_index_older_than_one_a_release_was_loaded_from_is_refused() {
    let Some((harness, store)) = loaded("rolled_back", 2).await else {
        return;
    };
    let catalog = &harness.service.catalog;
    let bucket = release::bucket(&store);
    let (first, next) = (release::version(0), release::version(1));
    release::change_index(&*store, |index| index["serial"] = json!(3)).await;
    catalog
        .load(&bucket, Some(&next))
        .await
        .expect("a newer index loads");
    catalog
        .load(&bucket, Some(&first))
        .await
        .expect("the same index loads again");

    release::change_index(&*store, |index| index["serial"] = json!(2)).await;
    let refused = catalog
        .load(&bucket, Some(&next))
        .await
        .expect_err("an older index is refused");
    assert_eq!(refused.code, "releases.index_rolled_back");
    assert_eq!(
        (&refused.params["serial"], &refused.params["newest"]),
        (&json!(2), &json!(3))
    );
    assert_eq!(
        catalog.current().await.unwrap().as_deref(),
        Some(first.as_str()),
        "the release served stays"
    );
}

#[tokio::test]
async fn a_new_release_is_swapped_in_whole_and_the_one_before_the_previous_is_dropped() {
    let Some((harness, store)) = loaded("swap", 3).await else {
        return;
    };
    let catalog = &harness.service.catalog;
    let (first, second, third) = (
        release::version(0),
        release::version(1),
        release::version(2),
    );
    let old_tag = format!("\"{first}\"");

    let swapped = catalog
        .load(&release::bucket(&store), Some(&second))
        .await
        .expect("the second version loads");
    assert!(
        swapped[0].dropped.is_empty(),
        "the release before stays, so going back is one statement"
    );
    let added = read(&harness, &format!("/v1/catalog/games/mtg/items/{ADDED}"))
        .await
        .expect(StatusCode::OK);
    assert_eq!(added.headers[RELEASE_HEADER], second.as_str());
    let call = Person::stranger()
        .anonymous(get("/v1/catalog/games"))
        .header("if-none-match", &old_tag);
    harness.send(call).await.expect(StatusCode::OK);

    let latest = catalog
        .load(&release::bucket(&store), None)
        .await
        .expect("the latest version loads");
    assert_eq!(latest[0].release, *third);
    assert_eq!(latest[0].dropped, std::slice::from_ref(&first));

    let mut admin = harness.database.admin().await;
    let kept: Vec<String> = sqlx::query_scalar(
        "SELECT release FROM catalog.releases WHERE dataset = 'catalog' ORDER BY release",
    )
    .fetch_all(&mut admin)
    .await
    .unwrap();
    assert_eq!(kept, [second, third.clone()]);
    for (release, tables) in [(&first, 0), (&third, 10)] {
        let partitions: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_class WHERE relnamespace = 'catalog'::regnamespace \
             AND relname LIKE '%\\_' || substr(md5($1), 1, 12)",
        )
        .bind(release)
        .fetch_one(&mut admin)
        .await
        .unwrap();
        assert_eq!(
            partitions, tables,
            "{release} has a partition of each table only while it is kept"
        );
    }
}

#[tokio::test]
async fn a_release_with_a_search_field_the_core_cannot_read_is_refused_and_nothing_changes() {
    let Some((harness, store)) = loaded("unreadable", 2).await else {
        return;
    };
    // A field of faces, each with a count, which no value of the core's is.
    let faces = json!({ "count": 2 });
    release::add_column(&*store, "search", 1, "search_items", "faces", faces).await;
    let catalog = &harness.service.catalog;
    let refused = catalog
        .load(&release::bucket(&store), Some(&release::version(1)))
        .await
        .expect_err("the release is refused");
    assert_eq!(refused.code, "request.failed");

    let answer = read(&harness, "/v1/search/mtg/items?q=bolt")
        .await
        .expect(StatusCode::OK);
    assert_eq!(answer.body["release"], release::version(0).as_str());
    assert_eq!(answer.body["items"][0]["item_id"], "lightning-bolt");
}

#[tokio::test]
async fn many_names_are_matched_to_their_items_at_once() {
    let Some((harness, _store)) = loaded("named_each", 1).await else {
        return;
    };
    let names = ["lightning bolt", "counterspell", "no such card"].map(str::to_owned);
    let named = harness
        .service
        .catalog
        .items_named_each(GAME, &names)
        .await
        .expect("the names are read");
    assert_eq!(named.len(), 2, "{named:?}");
    assert_eq!(named["lightning bolt"], ["lightning-bolt"]);
    assert_eq!(named["counterspell"], ["counterspell"]);
}
