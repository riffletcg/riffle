//! The social area: profiles, follows, likes, comments, and groups.

use axum::http::StatusCode;
use riffle_service_flags::Flags;
use riffle_service_kernel::UserId;
use serde_json::{Value, json};

use crate::harness::{FLAGGED, HELD_WORD, Harness, Person, Reply, delete, get, post, put};
use crate::moderation::{decide, notices, queued_where};

/// A handle no other person in this run has.
pub fn handle_of(person: &Person) -> String {
    format!("h{}", &person.user.0.simple().to_string()[20..])
}

/// Write a person's profile.
pub async fn write_profile(harness: &Harness, person: &Person, public: bool, bio: &str) -> Reply {
    let body = json!({ "handle": handle_of(person), "display_name": "Someone", "bio": bio, "public": public });
    harness
        .send(person.signed(put("/v1/social/profile", body)))
        .await
}

/// A person with a public profile others may comment on and follow.
pub async fn public_person(harness: &Harness) -> Person {
    let person = harness.person().await;
    write_profile(harness, &person, true, "")
        .await
        .expect(StatusCode::OK);
    person
}

/// Comment on someone's profile.
pub async fn comment_on(harness: &Harness, author: &Person, profile: UserId, body: &str) -> Reply {
    let comment = json!({ "kind": "social.profile", "target_id": profile, "body": body });
    harness
        .send(author.signed(post("/v1/social/comments", comment)))
        .await
}

/// The comments on a profile as someone sees them, or as someone signed out.
pub async fn comments_seen(
    harness: &Harness,
    viewer: Option<&Person>,
    profile: UserId,
) -> Vec<String> {
    let call = get(&format!(
        "/v1/social/comments?kind=social.profile&target_id={}",
        profile.0
    ));
    let call = match viewer {
        Some(viewer) => viewer.signed(call),
        None => Person::stranger().anonymous(call),
    };
    let reply = harness.send(call).await.expect(StatusCode::OK);
    let items = reply.body["items"]
        .as_array()
        .expect("a page has items")
        .clone();
    items
        .iter()
        .map(|comment| comment["body"].as_str().unwrap().to_owned())
        .collect()
}

/// The people a page of follows names.
fn ids(reply: &Reply) -> Vec<Value> {
    let items = reply.body["items"].as_array().expect("a page has items");
    items
        .iter()
        .map(|follow| follow["user_id"].clone())
        .collect()
}

#[tokio::test]
async fn a_profile_is_written_with_its_handle_folded_and_read_back_by_it() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    harness
        .send(person.signed(get("/v1/social/profile")))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");

    let written = format!("  {}-Case.X ", handle_of(&person).to_uppercase());
    let body = json!({ "handle": written, "display_name": "Lim", "bio": "Plays blue.", "avatar": "moon", "public": true });
    let reply = harness
        .send(person.signed(put("/v1/social/profile", body)))
        .await
        .expect(StatusCode::OK);
    let folded = format!("{}-case.x", handle_of(&person));
    assert_eq!(reply.body["handle"], folded);
    assert_eq!(
        (reply.body["avatar"].as_str(), reply.body["state"].as_str()),
        (Some("moon"), Some("shown"))
    );

    let own = harness
        .send(person.signed(get("/v1/social/profile")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(own.body["bio"], "Plays blue.");
    let path = format!("/v1/social/profiles/{}", folded.to_uppercase());
    let read = harness
        .send(Person::stranger().anonymous(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["user_id"], json!(person.user));
}

#[tokio::test]
async fn a_profile_is_refused_a_taken_handle_or_a_malformed_field() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let first = public_person(&harness).await;
    let second = harness.person().await;
    let profile = |handle: &str, name: &str, avatar: &str| {
        put(
            "/v1/social/profile",
            json!({ "handle": handle, "display_name": name, "avatar": avatar }),
        )
    };

    let taken = profile(&handle_of(&first).to_uppercase(), "Two", "plain");
    harness
        .send(second.signed(taken))
        .await
        .refused(StatusCode::CONFLICT, "social.handle_taken");
    let short = profile("ab", "Two", "plain");
    harness
        .send(second.signed(short))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "social.handle_invalid");
    let unnamed = harness
        .send(second.signed(profile(&handle_of(&second), "  ", "plain")))
        .await;
    assert_eq!(
        unnamed
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed")
            .body["params"]["field"],
        "display_name"
    );
    let drawn = harness
        .send(second.signed(profile(&handle_of(&second), "Two", "selfie")))
        .await;
    assert_eq!(
        drawn
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed")
            .body["params"]["field"],
        "avatar"
    );
    let missing = put("/v1/social/profile", json!({ "display_name": "Two" }));
    harness
        .send(second.signed(missing))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.body_malformed");
    let signed_out = profile(&handle_of(&second), "Two", "plain");
    harness
        .send(second.anonymous(signed_out))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn a_private_profile_is_seen_by_its_owner_alone() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let other = harness.person().await;
    write_profile(&harness, &owner, false, "")
        .await
        .expect(StatusCode::OK);
    let path = format!("/v1/social/profiles/{}", handle_of(&owner));

    harness
        .send(owner.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    harness
        .send(other.signed(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(Person::stranger().anonymous(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(other.anonymous(get("/v1/social/profiles/nobody-has-this")))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn a_profile_with_a_held_word_waits_for_a_person_before_others_see_it() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let reply = write_profile(&harness, &owner, true, &format!("A {HELD_WORD} here."))
        .await
        .expect(StatusCode::OK);
    assert_eq!(reply.body["state"], "held");
    let path = format!("/v1/social/profiles/{}", handle_of(&owner));
    harness
        .send(Person::stranger().anonymous(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    assert_eq!(
        harness
            .send(owner.signed(get(&path)))
            .await
            .expect(StatusCode::OK)
            .body["state"],
        "held"
    );
}

#[tokio::test]
async fn following_a_public_profile_lists_both_sides_and_tells_the_followed() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let followed = public_person(&harness).await;
    let follower = harness.person().await;
    let path = format!("/v1/social/follows/{}", followed.user.0);

    harness
        .send(follower.signed(put(&path, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(follower.signed(put(&path, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let following = harness
        .send(follower.signed(get("/v1/social/following")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(ids(&following), [json!(followed.user)]);
    let followers = harness
        .send(followed.signed(get("/v1/social/followers")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(ids(&followers), [json!(follower.user)]);

    let told = notices(&harness, &followed).await;
    let kinds: Vec<&str> = told
        .iter()
        .filter_map(|notice| notice["kind"].as_str())
        .collect();
    assert_eq!(
        kinds,
        ["social.followed"],
        "following twice tells the followed once"
    );

    harness
        .send(follower.signed(delete(&path)))
        .await
        .expect(StatusCode::NO_CONTENT);
    let following = harness
        .send(follower.signed(get("/v1/social/following")))
        .await
        .expect(StatusCode::OK);
    assert!(ids(&following).is_empty());
}

#[tokio::test]
async fn followers_are_read_a_page_at_a_time() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let followed = public_person(&harness).await;
    let path = format!("/v1/social/follows/{}", followed.user.0);
    let mut followers = Vec::new();
    for _v in 0..3 {
        let follower = harness.person().await;
        harness
            .send(follower.signed(put(&path, json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
        followers.push(json!(follower.user));
    }
    let first = harness
        .send(followed.signed(get("/v1/social/followers?page_size=2")))
        .await
        .expect(StatusCode::OK);
    let token = first.body["next_page_token"].as_str().unwrap();
    let second = harness
        .send(followed.signed(get(&format!(
            "/v1/social/followers?page_size=2&page_token={token}"
        ))))
        .await
        .expect(StatusCode::OK);
    assert_eq!([ids(&first), ids(&second)].concat(), followers);
    assert!(second.body.get("next_page_token").is_none());
}

#[tokio::test]
async fn following_is_refused_for_oneself_an_unseen_profile_or_someone_signed_out() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = public_person(&harness).await;
    let private = harness.person().await;
    write_profile(&harness, &private, false, "")
        .await
        .expect(StatusCode::OK);
    let follow = |user: &str| put(&format!("/v1/social/follows/{user}"), json!(null));

    harness
        .send(person.signed(follow(&person.user.0.to_string())))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "social.own");
    harness
        .send(person.signed(follow(&private.user.0.to_string())))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(person.signed(follow(&UserId::new().0.to_string())))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(person.signed(follow("not-an-id")))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(private.anonymous(follow(&person.user.0.to_string())))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    harness
        .send(private.anonymous(get("/v1/social/following")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    harness
        .send(private.anonymous(get("/v1/social/followers")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn likes_are_counted_for_everyone_and_marked_for_the_liker() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let liked = public_person(&harness).await;
    let liker = harness.person().await;
    let path = format!("/v1/social/likes/social.profile/{}", liked.user.0);

    harness
        .send(liker.signed(put(&path, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let mine = harness
        .send(liker.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(mine.body, json!({ "count": 1, "liked": true }));
    let anyone = harness
        .send(Person::stranger().anonymous(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(anyone.body, json!({ "count": 1, "liked": false }));

    harness
        .send(liker.signed(delete(&path)))
        .await
        .expect(StatusCode::NO_CONTENT);
    let after = harness
        .send(liker.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(after.body, json!({ "count": 0, "liked": false }));
}

#[tokio::test]
async fn a_like_is_refused_on_an_unknown_kind_an_unseen_thing_or_signed_out() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let private = harness.person().await;
    write_profile(&harness, &private, false, "")
        .await
        .expect(StatusCode::OK);
    let liker = harness.person().await;
    let like =
        |kind: &str, id: UserId| put(&format!("/v1/social/likes/{kind}/{}", id.0), json!(null));

    harness
        .send(liker.signed(like("social.nothing", private.user)))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "social.kind_unknown");
    harness
        .send(liker.signed(like("social.profile", private.user)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(liker.anonymous(like("social.profile", private.user)))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    let malformed = put("/v1/social/likes/social.profile/not-an-id", json!(null));
    harness
        .send(liker.signed(malformed))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn a_comment_is_shown_to_everyone_and_deleted_by_its_author_alone() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let other = harness.person().await;

    let added = comment_on(&harness, &author, owner.user, "  Nice list.  ")
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(
        (added.body["body"].as_str(), added.body["state"].as_str()),
        (Some("Nice list."), Some("shown"))
    );
    assert_eq!(
        comments_seen(&harness, None, owner.user).await,
        ["Nice list."]
    );
    assert_eq!(
        comments_seen(&harness, Some(&other), owner.user).await,
        ["Nice list."]
    );

    let path = format!(
        "/v1/social/comments/{}",
        added.body["comment_id"].as_str().unwrap()
    );
    harness
        .send(other.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(author.signed(delete(&path)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(author.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    assert!(comments_seen(&harness, None, owner.user).await.is_empty());
}

#[tokio::test]
async fn comments_are_read_a_page_at_a_time() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = public_person(&harness).await;
    for body in ["one", "two", "three"] {
        comment_on(&harness, &owner, owner.user, body)
            .await
            .expect(StatusCode::CREATED);
    }
    let first = format!(
        "/v1/social/comments?kind=social.profile&target_id={}&page_size=2",
        owner.user.0
    );
    let page = harness
        .send(owner.signed(get(&first)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(page.body["items"].as_array().unwrap().len(), 2);
    let token = page.body["next_page_token"]
        .as_str()
        .expect("a second page is named");
    let page = harness
        .send(owner.signed(get(&format!("{first}&page_token={token}"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(page.body["items"][0]["body"], "three");
    assert!(page.body["next_page_token"].is_null());
    let unread = get(&format!("{first}&page_token=garbage"));
    harness.send(owner.signed(unread)).await.refused(
        StatusCode::UNPROCESSABLE_ENTITY,
        "request.page_token_invalid",
    );
}

#[tokio::test]
async fn a_comment_is_refused_when_empty_on_an_unseen_thing_signed_out_or_with_a_link_from_a_new_account()
 {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = public_person(&harness).await;
    let private = harness.person().await;
    write_profile(&harness, &private, false, "")
        .await
        .expect(StatusCode::OK);
    let author = harness.person().await;

    let empty = comment_on(&harness, &author, owner.user, "   ").await;
    assert_eq!(
        empty
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed")
            .body["params"]["field"],
        "body"
    );
    comment_on(&harness, &author, private.user, "Hello")
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    comment_on(&harness, &author, owner.user, "See https://example.com")
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "moderation.links_not_allowed",
        );
    let anonymous = post(
        "/v1/social/comments",
        json!({ "kind": "social.profile", "target_id": owner.user, "body": "Hi" }),
    );
    harness
        .send(author.anonymous(anonymous))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    let unread = get("/v1/social/comments?kind=social.profile");
    harness
        .send(author.signed(unread))
        .await
        .refused(StatusCode::BAD_REQUEST, "request.query_malformed");
}

#[tokio::test]
async fn a_comment_the_check_distrusts_is_shown_to_its_author_alone() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = public_person(&harness).await;
    let author = harness.person().await;

    let flagged = comment_on(&harness, &author, owner.user, &format!("Text {FLAGGED}"))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(flagged.body["state"], "held");
    let worded = comment_on(&harness, &author, owner.user, &format!("A {HELD_WORD}."))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(worded.body["state"], "held");

    assert!(
        comments_seen(&harness, Some(&owner), owner.user)
            .await
            .is_empty()
    );
    assert!(comments_seen(&harness, None, owner.user).await.is_empty());
    assert_eq!(
        comments_seen(&harness, Some(&author), owner.user)
            .await
            .len(),
        2
    );
}

#[tokio::test]
async fn a_blocked_authors_comments_and_profile_are_hidden_from_the_one_who_blocked_them() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let author = public_person(&harness).await;
    let viewer = public_person(&harness).await;
    comment_on(&harness, &author, viewer.user, "Hello there")
        .await
        .expect(StatusCode::CREATED);

    let block = format!("/v1/moderation/blocks/{}", author.user.0);
    harness
        .send(viewer.signed(put(&block, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    assert!(
        comments_seen(&harness, Some(&viewer), viewer.user)
            .await
            .is_empty()
    );
    assert_eq!(
        comments_seen(&harness, None, viewer.user).await,
        ["Hello there"]
    );
    let profile = format!("/v1/social/profiles/{}", handle_of(&author));
    harness
        .send(viewer.signed(get(&profile)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let follow = format!("/v1/social/follows/{}", author.user.0);
    harness
        .send(viewer.signed(put(&follow, json!(null))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn names_are_read_only_from_profiles_the_reader_may_see_and_never_with_an_address() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (shown, blocked, reader) = (
        public_person(&harness).await,
        public_person(&harness).await,
        harness.person().await,
    );
    let private = harness.person().await;
    write_profile(&harness, &private, false, "")
        .await
        .expect(StatusCode::OK);
    write_profile(&harness, &reader, false, "")
        .await
        .expect(StatusCode::OK);
    let nobody = harness.person().await;
    let block = format!("/v1/moderation/blocks/{}", blocked.user.0);
    harness
        .send(reader.signed(put(&block, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);

    let asked = [&shown, &blocked, &private, &nobody, &reader]
        .map(|person| person.user.0.to_string())
        .join(",");
    let names = harness
        .send(reader.signed(get(&format!("/v1/social/names?ids={asked}"))))
        .await
        .expect(StatusCode::OK);
    let mut expected = [&shown, &reader].map(|person| {
        json!({ "user_id": person.user, "handle": handle_of(person), "display_name": "Someone" })
    });
    expected.sort_by_key(|name| name["user_id"].as_str().unwrap().to_owned());
    assert_eq!(
        names.body,
        json!(expected),
        "a public profile and the reader's own; not one blocked, private, or missing"
    );
    harness
        .send(reader.signed(get("/v1/social/names?ids=someone")))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "social.ids_malformed");
    harness
        .send(Person::stranger().anonymous(get(&format!("/v1/social/names?ids={asked}"))))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn comments_are_refused_while_their_flag_is_off() {
    let Some(harness) = Harness::with(|config| config.flags = Flags::on([])).await else {
        return;
    };
    let owner = public_person(&harness).await;
    comment_on(&harness, &owner, owner.user, "Hello")
        .await
        .refused(StatusCode::NOT_FOUND, "social.comments_off");
    let list = get(&format!(
        "/v1/social/comments?kind=social.profile&target_id={}",
        owner.user.0
    ));
    harness
        .send(owner.signed(list))
        .await
        .refused(StatusCode::NOT_FOUND, "social.comments_off");
    let remove = delete(&format!("/v1/social/comments/{}", owner.user.0));
    harness
        .send(owner.signed(remove))
        .await
        .refused(StatusCode::NOT_FOUND, "social.comments_off");
}

/// Make a group as its owner.
pub async fn group(harness: &Harness, owner: &Person) -> String {
    let made = post(
        "/v1/social/playgroups",
        json!({ "name": "Friday Commander", "kind": "playgroup" }),
    );
    let made = harness
        .send(owner.signed(made))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(
        made.body["members"],
        json!([{ "user_id": owner.user, "role": "owner" }])
    );
    made.body["group_id"].as_str().unwrap().to_owned()
}

/// Make a group of an owner and members.
pub async fn group_of(harness: &Harness, owner: &Person, members: &[&Person]) -> String {
    let made = group(harness, owner).await;
    for member in members {
        let path = format!("/v1/social/playgroups/{made}/members/{}", member.user.0);
        harness
            .send(owner.signed(put(&path, json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    made
}

#[tokio::test]
async fn a_group_is_made_joined_read_by_its_members_and_left() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let member = harness.person().await;
    let outsider = harness.person().await;
    let group = group(&harness, &owner).await;
    let path = format!("/v1/social/playgroups/{group}");
    let membership = format!("{path}/members/{}", member.user.0);

    harness
        .send(member.signed(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(owner.signed(put(&membership, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let read = harness
        .send(member.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["members"].as_array().unwrap().len(), 2);
    let listed = harness
        .send(member.signed(get("/v1/social/playgroups")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(listed.body[0]["group_id"], group.as_str());
    assert!(
        listed.body[0].get("members").is_none(),
        "a list leaves members out"
    );
    harness
        .send(outsider.signed(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");

    let by_outsider = format!("{path}/members/{}", outsider.user.0);
    harness
        .send(outsider.signed(put(&by_outsider, json!(null))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(member.signed(put(&by_outsider, json!(null))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let owner_out = format!("{path}/members/{}", owner.user.0);
    harness
        .send(owner.signed(delete(&owner_out)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");

    harness
        .send(member.signed(delete(&membership)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(member.signed(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(owner.signed(put(&membership, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(owner.signed(delete(&membership)))
        .await
        .expect(StatusCode::NO_CONTENT);
}

#[tokio::test]
async fn someone_who_blocked_the_owner_cannot_be_added_to_their_group() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let blocker = harness.person().await;
    let group = group(&harness, &owner).await;
    let block = format!("/v1/moderation/blocks/{}", owner.user.0);
    harness
        .send(blocker.signed(put(&block, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let add = format!("/v1/social/playgroups/{group}/members/{}", blocker.user.0);
    harness
        .send(owner.signed(put(&add, json!(null))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn a_group_is_refused_a_malformed_name_or_kind() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    for (name, kind, field) in [
        ("  ", "playgroup", "name"),
        (&"x".repeat(81) as &str, "playgroup", "name"),
        ("Fine", "book_club", "kind"),
    ] {
        let made = post(
            "/v1/social/playgroups",
            json!({ "name": name, "kind": kind }),
        );
        let refused = harness.send(owner.signed(made)).await;
        assert_eq!(
            refused
                .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed")
                .body["params"]["field"],
            field
        );
    }
    let anonymous = post(
        "/v1/social/playgroups",
        json!({ "name": "Fine", "kind": "testing_team" }),
    );
    harness
        .send(owner.anonymous(anonymous))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn a_group_whose_name_is_held_is_its_owners_alone_until_staff_show_it() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, member, staff) = (
        harness.person().await,
        harness.person().await,
        harness.staff().await,
    );
    let made = harness
        .send(owner.signed(post(
            "/v1/social/playgroups",
            json!({ "name": format!("The {HELD_WORD} club"), "kind": "playgroup" }),
        )))
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(made.body["moderation"], "held");
    let group = made.body["group_id"].as_str().unwrap().to_owned();
    let path = format!("/v1/social/playgroups/{group}");
    harness
        .send(owner.signed(put(
            &format!("{path}/members/{}", member.user.0),
            json!(null),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(member.signed(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(owner.signed(get(&path)))
        .await
        .expect(StatusCode::OK);

    let entry = queued_where(&harness, &staff, |entry| {
        entry["kind"] == "social.group" && entry["target_id"] == group.as_str()
    })
    .await
    .expect("the name waits for a person");
    decide(&harness, &staff, &entry, "approve").await;
    let read = harness
        .send(member.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["moderation"], "shown");
}

#[tokio::test]
async fn a_gauntlet_is_set_by_the_owner_and_read_by_members() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let member = harness.person().await;
    let group = group(&harness, &owner).await;
    let path = format!("/v1/social/playgroups/{group}");
    harness
        .send(owner.signed(put(
            &format!("{path}/members/{}", member.user.0),
            json!(null),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);

    let archetypes = json!([{ "name": "Burn" }, { "name": "Tron" }]);
    harness
        .send(owner.signed(put(&format!("{path}/gauntlets/modern"), archetypes.clone())))
        .await
        .expect(StatusCode::NO_CONTENT);
    let read = harness
        .send(member.signed(get(&format!("{path}/gauntlets"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        read.body,
        json!([{ "format": "modern", "archetypes": archetypes, "moderation": "shown" }])
    );

    let by_member = put(&format!("{path}/gauntlets/legacy"), json!([]));
    harness
        .send(member.signed(by_member))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let too_many = Value::Array(vec![json!({ "name": "Burn" }); 101]);
    let long_name = json!([{ "name": "x".repeat(81) }]);
    for refused in [too_many, long_name] {
        harness
            .send(owner.signed(put(&format!("{path}/gauntlets/modern"), refused)))
            .await
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
    }
    let held = json!([{ "name": format!("{HELD_WORD} storm") }]);
    harness
        .send(owner.signed(put(&format!("{path}/gauntlets/legacy"), held)))
        .await
        .expect(StatusCode::NO_CONTENT);
    let formats = |person: &Person| {
        let call = person.signed(get(&format!("{path}/gauntlets")));
        async {
            let read = harness.send(call).await.expect(StatusCode::OK).body;
            read.as_array()
                .unwrap()
                .iter()
                .map(|gauntlet| gauntlet["format"].clone())
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(
        formats(&member).await,
        [json!("modern")],
        "a held gauntlet waits"
    );
    assert_eq!(formats(&owner).await, [json!("legacy"), json!("modern")]);
    let not_a_list = put(
        &format!("{path}/gauntlets/modern"),
        json!({ "name": "Burn" }),
    );
    harness
        .send(owner.signed(not_a_list))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.body_malformed");
    let outsider = harness.person().await;
    let unseen = harness
        .send(outsider.signed(get(&format!("{path}/gauntlets"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(unseen.body, json!([]));
}

#[tokio::test]
async fn a_group_is_deleted_by_its_owner_alone() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let member = harness.person().await;
    let group = group(&harness, &owner).await;
    let path = format!("/v1/social/playgroups/{group}");
    harness
        .send(owner.signed(put(
            &format!("{path}/members/{}", member.user.0),
            json!(null),
        )))
        .await
        .expect(StatusCode::NO_CONTENT);

    harness
        .send(member.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(owner.signed(delete(&path)))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(owner.signed(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(owner.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}
