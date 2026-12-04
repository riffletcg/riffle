//! Lists: a readable version kept in the core's list text and read into its lines; a list
//! or custom item shared by link, with a group, or with anyone, and held by moderation until
//! it may be shown; editing a list with someone; and suggestions.

use axum::http::StatusCode;
use riffle_service_kernel::SpaceId;
use serde_json::{Value, json};

use crate::catalog::loaded;
use crate::harness::{HELD_WORD, Harness, Person, delete, get, post, put};
use crate::moderation::{decide, notices, queued_where};
use crate::social::group_of;
use crate::sync::{change, let_read, push};

const TEXT: &str = "4 Lightning Bolt\n1 Black Lotus\n2 Not A Card\n";

/// A person who let the service read their lists, with a list of a visibility and one saved
/// version of it.
pub async fn saved(harness: &Harness, visibility: &str) -> Person {
    let owner = harness.person().await;
    let answers = save_list(harness, &owner, json!({ "visibility": visibility })).await;
    assert!(
        answers.iter().all(|answer| answer["kind"] == "accepted"),
        "{answers:?}"
    );
    owner
}

/// Let the service read a person's lists, and save the list `burn` with these fields and one
/// version, giving the answer to each change.
pub async fn save_list(harness: &Harness, owner: &Person, fields: Value) -> Vec<Value> {
    for entity in ["lists", "list_versions"] {
        let_read(harness, owner, entity).await;
    }
    let mut list = json!({ "name": "Burn", "game": "mtg", "kind": "deck", "format": "modern" });
    list.as_object_mut()
        .unwrap()
        .extend(fields.as_object().unwrap().clone());
    let version = json!({ "list_id": "burn", "name": "Burn", "game": "mtg", "text": TEXT, "saved_at": "2026-12-02T10:00:00Z" });
    push(
        harness,
        owner,
        &[
            change(owner, "lists", "burn", "create", Some(list)),
            change(
                owner,
                "list_versions",
                "burn-1",
                "new_version",
                Some(version),
            ),
        ],
    )
    .await
}

pub fn path(owner: &Person) -> String {
    format!("/v1/lists/spaces/{}/lists/burn", SpaceId::from(owner.user))
}

fn lines(list: &Value) -> Vec<(i64, String, Value)> {
    let entries = list["version"]["entries"].as_array().expect("lines");
    entries
        .iter()
        .map(|entry| {
            let name = entry["name"].as_str().unwrap_or_default().to_owned();
            (
                entry["count"].as_i64().unwrap_or_default(),
                name,
                entry["item_id"].clone(),
            )
        })
        .collect()
}

#[tokio::test]
async fn a_readable_version_is_kept_as_list_text_and_read_into_lines_matched_to_the_release() {
    let Some((harness, _store)) = loaded("lists_lines", 1).await else {
        return;
    };
    let owner = saved(&harness, "private").await;
    let list = harness
        .send(owner.signed(get(&path(&owner))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        list.body["version"]["text"], TEXT,
        "the text is kept as it was written"
    );
    let read = lines(&list.body);
    assert_eq!(read[0], (4, "Lightning Bolt".to_owned(), read[0].2.clone()));
    assert_eq!(read[1], (1, "Black Lotus".to_owned(), json!("black-lotus")));
    assert_eq!(
        read[2],
        (2, "Not A Card".to_owned(), Value::Null),
        "a name of no item is kept, unmatched"
    );
}

#[tokio::test]
async fn a_private_list_is_read_by_its_owner_alone() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = saved(&harness, "private").await;
    let other = harness.person().await;
    harness
        .send(other.signed(get(&path(&owner))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(Person::stranger().anonymous(get(&path(&owner))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(owner.signed(post("/v1/lists/own/burn/links", json!(null))))
        .await
        .refused(StatusCode::CONFLICT, "lists.not_shareable");
}

#[tokio::test]
async fn a_public_list_is_read_and_listed_by_anyone() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = saved(&harness, "public").await;
    let read = harness
        .send(Person::stranger().anonymous(get(&path(&owner))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["name"], "Burn");
    let listed = harness
        .send(Person::stranger().anonymous(get("/v1/lists/public?game=mtg&page_size=100")))
        .await
        .expect(StatusCode::OK);
    let mine = listed.body["items"]
        .as_array()
        .expect("a page")
        .iter()
        .any(|list| list["space_id"] == json!(owner.user.0) && list["list_id"] == "burn");
    assert!(mine, "{}", listed.body);
}

#[tokio::test]
async fn a_list_shared_by_link_is_read_with_the_link_until_its_links_are_removed() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = saved(&harness, "link").await;
    let link = harness
        .send(owner.signed(post("/v1/lists/own/burn/links", json!(null))))
        .await
        .expect(StatusCode::CREATED);
    let linked = link.body["path"].as_str().expect("a path").to_owned();
    let stranger = Person::stranger();
    let read = harness
        .send(stranger.anonymous(get(&linked)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["version"]["text"], TEXT);
    harness
        .send(stranger.anonymous(get(&path(&owner))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(owner.signed(delete("/v1/lists/own/burn/links")))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(stranger.anonymous(get(&linked)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn another_persons_public_list_is_never_part_of_ones_own_sync() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    saved(&harness, "public").await;
    let reader = harness.person().await;
    let space = SpaceId::from(reader.user);
    let pulled = harness
        .send(reader.signed(get(&format!("/v1/sync/{space}/changes?snapshot=1"))))
        .await
        .expect(StatusCode::OK);
    let none = |value: &Value| value.as_array().is_none_or(Vec::is_empty);
    assert!(
        none(&pulled.body["changes"]),
        "a snapshot holds the space's own rows only"
    );
    let digests = harness
        .send(reader.signed(get(&format!("/v1/sync/{space}/digests"))))
        .await
        .expect(StatusCode::OK);
    assert!(
        none(&digests.body["entities"]),
        "digests count the space's own rows only"
    );
    let mut edit = change(&reader, "lists", "burn", "set_fields", None);
    edit["base_version"] = json!(1);
    let answers = push(&harness, &reader, &[edit]).await;
    assert_eq!(
        answers[0]["kind"], "gone",
        "another space's row of the same id is not this one's"
    );
}

#[tokio::test]
async fn a_list_shared_with_a_group_is_read_by_its_members_alone() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, member, outsider) = (
        harness.person().await,
        harness.person().await,
        harness.person().await,
    );
    let group = group_of(&harness, &owner, &[&member]).await;
    let elsewhere = group_of(&harness, &outsider, &[]).await;
    let answers = save_list(
        &harness,
        &owner,
        json!({ "visibility": "group", "group_id": elsewhere }),
    )
    .await;
    assert_eq!(
        answers[0]["code"], "lists.group_unknown",
        "a list is shared only with a group its owner is in"
    );
    let answers = save_list(
        &harness,
        &owner,
        json!({ "visibility": "group", "group_id": group }),
    )
    .await;
    assert_eq!(answers[0]["kind"], "accepted", "{answers:?}");
    let read = harness
        .send(member.signed(get(&path(&owner))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["group_id"], group.as_str());
    harness
        .send(outsider.signed(get(&path(&owner))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(Person::stranger().anonymous(get(&path(&owner))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

/// Rename the public list `burn` from the version it is at.
async fn rename(harness: &Harness, owner: &Person, name: &str, base: u32) -> Vec<Value> {
    let fields = json!({ "name": name, "game": "mtg", "kind": "deck", "format": "modern", "visibility": "public" });
    let mut renamed = change(owner, "lists", "burn", "set_fields", Some(fields));
    renamed["base_version"] = json!(base);
    push(harness, owner, &[renamed]).await
}

#[tokio::test]
async fn a_public_list_with_a_held_word_waits_for_staff_and_a_removed_one_stays_hidden() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = harness.person().await;
    let name = format!("Burn {HELD_WORD}");
    let answers = save_list(
        &harness,
        &owner,
        json!({ "visibility": "public", "name": name }),
    )
    .await;
    assert_eq!(answers[0]["kind"], "accepted", "{answers:?}");
    let stranger = Person::stranger();
    harness
        .send(stranger.anonymous(get(&path(&owner))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(owner.signed(get(&path(&owner))))
        .await
        .expect(StatusCode::OK);

    let held =
        |entry: &Value| entry["kind"] == "lists.list" && entry["author_id"] == json!(owner.user);
    let entry = queued_where(&harness, &staff, held)
        .await
        .expect("the held list waits in the queue");
    decide(&harness, &staff, &entry, "approve").await;
    harness
        .send(stranger.anonymous(get(&path(&owner))))
        .await
        .expect(StatusCode::OK);

    let answers = rename(&harness, &owner, &format!("Burn again {HELD_WORD}"), 1).await;
    assert_eq!(answers[0]["kind"], "accepted", "{answers:?}");
    let entry = queued_where(&harness, &staff, held)
        .await
        .expect("the changed name waits again");
    decide(&harness, &staff, &entry, "remove").await;
    let answers = rename(&harness, &owner, "Burn", 2).await;
    assert_eq!(answers[0]["kind"], "accepted", "{answers:?}");
    harness
        .send(stranger.anonymous(get(&path(&owner))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn a_custom_item_is_shared_like_a_list_and_needs_its_name_and_faces() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let_read(&harness, &owner, "custom_items").await;
    let item = json!({
        "game_id": "mtg", "component": "card", "name": "Homebrew Bolt",
        "faces": [{ "name": "Homebrew Bolt", "text": "Deal 3 damage." }], "visibility": "public",
    });
    let answers = push(
        &harness,
        &owner,
        &[
            change(&owner, "custom_items", "brew-1", "create", Some(item)),
            change(
                &owner,
                "custom_items",
                "brew-2",
                "create",
                Some(json!({ "game_id": "mtg", "visibility": "public" })),
            ),
        ],
    )
    .await;
    assert_eq!(answers[0]["kind"], "accepted", "{answers:?}");
    assert_eq!(answers[1]["code"], "sync.row_malformed");
    let path = format!(
        "/v1/lists/spaces/{}/custom-items/brew-1",
        SpaceId::from(owner.user)
    );
    let read = harness
        .send(Person::stranger().anonymous(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["name"], "Homebrew Bolt");
}

/// An owner with a private list `burn`, and someone in a group with them who edits it.
async fn collaborating(harness: &Harness) -> (Person, Person) {
    let owner = saved(harness, "private").await;
    let editor = harness.person().await;
    group_of(harness, &owner, &[&editor]).await;
    let add = format!("/v1/lists/own/burn/collaborators/{}", editor.user.0);
    harness
        .send(owner.signed(put(&add, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    (owner, editor)
}

#[tokio::test]
async fn a_collaborator_reads_the_list_and_saves_a_version_into_the_owners_space() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, editor) = collaborating(&harness).await;
    let kinds: Vec<Value> = notices(&harness, &editor)
        .await
        .iter()
        .map(|notice| notice["kind"].clone())
        .collect();
    assert!(
        kinds.contains(&json!("lists.collaborator_added")),
        "{kinds:?}"
    );
    harness
        .send(editor.signed(get(&path(&owner))))
        .await
        .expect(StatusCode::OK);

    let text = "4 Lightning Bolt\n4 Lava Spike\n";
    let mut version = change(
        &owner,
        "list_versions",
        "burn-2",
        "new_version",
        Some(json!({ "list_id": "burn", "name": "Burn", "game": "mtg", "text": text })),
    );
    version["space_id"] = json!(SpaceId::from(owner.user).to_string());
    let save = format!("{}/versions", path(&owner));
    let saved = harness
        .send(editor.signed(post(&save, json!({ "change": version }))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(saved.body["answer"]["kind"], "accepted", "{}", saved.body);
    let read = harness
        .send(owner.signed(get(&path(&owner))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        read.body["version"]["text"], text,
        "the newest version is the editor's"
    );

    let not_a_version = change(
        &owner,
        "lists",
        "burn",
        "set_fields",
        Some(json!({ "name": "Mine" })),
    );
    harness
        .send(editor.signed(post(&save, json!({ "change": not_a_version }))))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "lists.not_a_version");
    let remove = format!("/v1/lists/own/burn/collaborators/{}", editor.user.0);
    harness
        .send(owner.signed(delete(&remove)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(editor.signed(post(&save, json!({ "change": version }))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(editor.signed(get(&path(&owner))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn only_someone_in_a_group_with_the_owner_can_be_asked_to_edit() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = saved(&harness, "private").await;
    let stranger = harness.person().await;
    let add = format!("/v1/lists/own/burn/collaborators/{}", stranger.user.0);
    harness
        .send(owner.signed(put(&add, json!(null))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn a_suggestion_reaches_the_owner_who_answers_it_and_others_see_only_their_own() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = saved(&harness, "public").await;
    let (author, other) = (harness.person().await, harness.person().await);
    let suggestions = format!("{}/suggestions", path(&owner));
    let sent = harness
        .send(author.signed(post(
            &suggestions,
            json!({ "adds": [{ "count": 2, "name": "Lava Spike" }], "cuts": [{ "count": 1, "name": "Black Lotus" }], "note": "Cheaper." }),
        )))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(sent.body["moderation"], "shown");
    let kinds: Vec<Value> = notices(&harness, &owner)
        .await
        .iter()
        .map(|notice| notice["kind"].clone())
        .collect();
    assert!(kinds.contains(&json!("lists.suggested")), "{kinds:?}");
    let seen = |person: &Person| {
        let call = person.signed(get(&suggestions));
        async { harness.send(call).await.expect(StatusCode::OK).body }
    };
    assert_eq!(seen(&owner).await.as_array().unwrap().len(), 1);
    assert_eq!(seen(&author).await.as_array().unwrap().len(), 1);
    assert_eq!(
        seen(&other).await,
        json!([]),
        "a suggestion is its author's and the owner's"
    );

    let answer = format!(
        "/v1/lists/suggestions/{}/state",
        sent.body["suggestion_id"].as_str().unwrap()
    );
    harness
        .send(author.signed(put(&answer, json!({ "state": "accepted" }))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let answered = harness
        .send(owner.signed(put(&answer, json!({ "state": "accepted" }))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(answered.body["state"], "accepted");
    harness
        .send(author.signed(post(&suggestions, json!({}))))
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "lists.suggestion_malformed",
        );
}

#[tokio::test]
async fn shared_content_is_refused_while_its_flag_is_off() {
    let Some(harness) = Harness::with(|config| {
        config.flags = riffle_service_flags::Flags::on([riffle_service_social::COMMENTS.name]);
    })
    .await
    else {
        return;
    };
    let owner = saved(&harness, "public").await;
    let author = harness.person().await;
    harness
        .send(author.signed(post(
            &format!("{}/suggestions", path(&owner)),
            json!({ "note": "Hello." }),
        )))
        .await
        .refused(StatusCode::NOT_FOUND, "lists.public_content_off");
}
