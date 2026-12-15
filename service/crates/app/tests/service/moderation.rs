//! The moderation area: blocks, reports, the review queue, trust levels, and copyright
//! notices, carried out where the text lives through the `Moderated` interface. What the
//! check writes down and what a decision does where the text lives travel by the relay, so a
//! test delivers before it looks.

use axum::http::StatusCode;
use riffle_service::config::Mail;
use riffle_service_kernel::{TrustLevel, UserId};
use riffle_service_moderation::{QUEUE_OBJECTIVE, Visibility};
use serde_json::{Value, json};

use crate::harness::{FLAGGED, Harness, Person, delete, get, post, put};
use crate::social::{comment_on, comments_seen, handle_of, public_person, write_profile};

/// The pending queue entry about a thing, read through every page of the queue.
async fn queued(harness: &Harness, staff: &Person, target: &str) -> Option<Value> {
    queued_where(harness, staff, |entry| entry["target_id"] == target).await
}

/// The first pending queue entry that passes a test, read through every page of the queue
/// once every waiting event is delivered.
pub async fn queued_where(
    harness: &Harness,
    staff: &Person,
    wanted: impl Fn(&Value) -> bool,
) -> Option<Value> {
    harness.deliver().await;
    paged_find(harness, staff, "/v1/moderation/staff/queue?", wanted).await
}

/// The first item of a paged list that passes a test, read through every page. The path
/// ends where the next query parameter goes.
async fn paged_find(
    harness: &Harness,
    person: &Person,
    path: &str,
    wanted: impl Fn(&Value) -> bool,
) -> Option<Value> {
    let mut page_path = format!("{path}page_size=100");
    loop {
        let page = harness
            .send(person.signed(get(&page_path)))
            .await
            .expect(StatusCode::OK);
        let found = page.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|item| wanted(item))
            .cloned();
        match (found, page.body["next_page_token"].as_str()) {
            (Some(item), _) => return Some(item),
            (None, Some(token)) => page_path = format!("{path}page_size=100&page_token={token}"),
            (None, None) => return None,
        }
    }
}

/// The copyright notice with an id, as staff read it.
async fn takedown_listed(harness: &Harness, staff: &Person, takedown: &str) -> Option<Value> {
    paged_find(
        harness,
        staff,
        "/v1/moderation/staff/takedowns?",
        |notice| notice["takedown_id"] == takedown,
    )
    .await
}

/// Decide a queue entry, and carry the decision out where the text lives.
pub async fn decide(harness: &Harness, staff: &Person, entry: &Value, decision: &str) -> Value {
    let path = format!(
        "/v1/moderation/staff/queue/{}/decide",
        entry["entry_id"].as_str().unwrap()
    );
    let decided = harness
        .send(staff.signed(post(&path, json!({ "decision": decision }))))
        .await
        .expect(StatusCode::OK)
        .body;
    harness.deliver().await;
    decided
}

/// The kinds of notice a person has been sent in the app, once every waiting event is
/// delivered.
pub async fn notices(harness: &Harness, person: &Person) -> Vec<Value> {
    harness.deliver().await;
    let reply = harness
        .send(person.signed(get("/v1/notifications")))
        .await
        .expect(StatusCode::OK);
    reply.body["items"].as_array().unwrap().clone()
}

/// Make an account as old as it would be after some days, and work its level out again.
async fn age(harness: &Harness, person: &Person, days: i32) -> TrustLevel {
    let mut admin = harness.database.admin().await;
    sqlx::query("UPDATE accounts.users SET created_at = now() - make_interval(days => $2) WHERE user_id = $1")
        .bind(person.user.0)
        .bind(days)
        .execute(&mut admin)
        .await
        .expect("an account's age can be set by the database's owner");
    harness
        .service
        .moderation
        .refresh_trust(person.user)
        .await
        .expect("a level is worked out")
}

fn report(kind: &str, target: &str, reason: &str) -> crate::harness::Call {
    post(
        "/v1/moderation/reports",
        json!({ "kind": kind, "target_id": target, "reason": reason }),
    )
}

#[tokio::test]
async fn blocks_are_put_listed_and_taken_back() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let other = UserId::new();
    let path = format!("/v1/moderation/blocks/{}", other.0);

    harness
        .send(person.signed(put(&path, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(person.signed(put(&path, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let listed = harness
        .send(person.signed(get("/v1/moderation/blocks")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(listed.body, json!({ "items": [other] }));
    harness
        .send(person.signed(delete(&path)))
        .await
        .expect(StatusCode::NO_CONTENT);
    let listed = harness
        .send(person.signed(get("/v1/moderation/blocks")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(listed.body, json!({ "items": [] }));

    let own = format!("/v1/moderation/blocks/{}", person.user.0);
    harness
        .send(person.signed(put(&own, json!(null))))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "moderation.own_text");
    harness
        .send(person.anonymous(put(&path, json!(null))))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    harness
        .send(person.anonymous(get("/v1/moderation/blocks")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn blocks_are_listed_a_page_at_a_time() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let mut blocked: Vec<UserId> = (0..3).map(|_v| UserId::new()).collect();
    for user in &blocked {
        let path = format!("/v1/moderation/blocks/{}", user.0);
        harness
            .send(person.signed(put(&path, json!(null))))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    blocked.sort_by_key(|user| user.0);

    let first = harness
        .send(person.signed(get("/v1/moderation/blocks?page_size=2")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(first.body["items"], json!(blocked[..2]));
    let token = first.body["next_page_token"].as_str().unwrap();
    let rest = harness
        .send(person.signed(get(&format!(
            "/v1/moderation/blocks?page_size=2&page_token={token}"
        ))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(rest.body, json!({ "items": blocked[2..] }));
}

#[tokio::test]
async fn a_new_account_starts_at_the_lowest_level_and_rises_with_age() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let me = harness
        .send(person.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(me.body["trust_level"], 0);

    assert_eq!(age(&harness, &person, 2).await, TrustLevel(1));
    assert_eq!(age(&harness, &person, 20).await, TrustLevel(2));
    assert_eq!(age(&harness, &person, 90).await, TrustLevel(3));
    let me = harness
        .send(person.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(me.body["trust_level"], 3);
}

#[tokio::test]
async fn a_text_removed_by_a_decision_costs_its_author_a_level() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    assert_eq!(age(&harness, &author, 20).await, TrustLevel(2));
    let comment = comment_on(&harness, &author, owner.user, "A plain remark")
        .await
        .expect(StatusCode::CREATED);
    let id = comment.body["comment_id"].as_str().unwrap().to_owned();

    for reporter in [harness.person().await, harness.person().await] {
        age(&harness, &reporter, 20).await;
        harness
            .send(reporter.signed(report("social.comment", &id, "abuse")))
            .await
            .expect(StatusCode::ACCEPTED);
    }
    let entry = queued(&harness, &staff, &id)
        .await
        .expect("reports of weight six hide the comment");
    decide(&harness, &staff, &entry, "remove").await;
    let me = harness
        .send(author.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(me.body["trust_level"], 1);
}

#[tokio::test]
async fn a_link_is_allowed_once_an_account_has_risen_a_level() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    age(&harness, &author, 2).await;
    let reply = comment_on(&harness, &author, owner.user, "See https://example.com")
        .await
        .expect(StatusCode::CREATED);
    assert_eq!(reply.body["state"], "shown");
}

#[tokio::test]
async fn reports_weigh_by_the_reporters_level_and_enough_weight_hides_the_text() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let comment = comment_on(&harness, &author, owner.user, "Something rude")
        .await
        .expect(StatusCode::CREATED);
    let id = comment.body["comment_id"].as_str().unwrap().to_owned();

    let senior = harness.person().await;
    age(&harness, &senior, 20).await;
    harness
        .send(senior.signed(report("social.comment", &id, "abuse")))
        .await
        .expect(StatusCode::ACCEPTED);
    let newcomer = harness.person().await;
    harness
        .send(newcomer.signed(report("social.comment", &id, "spam")))
        .await
        .expect(StatusCode::ACCEPTED);
    assert_eq!(
        comments_seen(&harness, None, owner.user).await,
        ["Something rude"],
        "a weight of four leaves it shown"
    );
    assert!(queued(&harness, &staff, &id).await.is_none());

    let reports = format!("/v1/moderation/staff/reports?kind=social.comment&target_id={id}");
    let listed = harness
        .send(staff.signed(get(&reports)))
        .await
        .expect(StatusCode::OK);
    let weights: Vec<i64> = listed.body["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|report| report["weight"].as_i64().unwrap())
        .collect();
    assert_eq!(weights, [3, 1]);
    assert_eq!(listed.body["items"][0]["text_reported"], "Something rude");

    let third = harness.person().await;
    harness
        .send(third.signed(report("social.comment", &id, "other")))
        .await
        .expect(StatusCode::ACCEPTED);
    harness.deliver().await;
    assert!(
        comments_seen(&harness, None, owner.user).await.is_empty(),
        "a weight of five hides it"
    );
    let entry = queued(&harness, &staff, &id)
        .await
        .expect("the hidden text waits for a person");
    assert_eq!(entry["reason"], "reports");
    assert_eq!(
        comments_seen(&harness, Some(&author), owner.user).await,
        ["Something rude"],
        "its author still sees it"
    );
}

#[tokio::test]
async fn a_report_is_refused_for_ones_own_text_twice_or_when_malformed() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let comment = comment_on(&harness, &author, owner.user, "Fine words")
        .await
        .expect(StatusCode::CREATED);
    let id = comment.body["comment_id"].as_str().unwrap().to_owned();
    let reporter = harness.person().await;

    harness
        .send(author.signed(report("social.comment", &id, "spam")))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "moderation.own_text");
    harness
        .send(reporter.signed(report("social.comment", &id, "spam")))
        .await
        .expect(StatusCode::ACCEPTED);
    harness
        .send(reporter.signed(report("social.comment", &id, "abuse")))
        .await
        .refused(StatusCode::CONFLICT, "moderation.reported");
    let malformed = harness
        .send(reporter.signed(report("social.comment", &id, "dislike")))
        .await;
    assert_eq!(
        malformed
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed")
            .body["params"]["field"],
        "reason"
    );
    harness
        .send(reporter.signed(report("market.offer", &id, "spam")))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "moderation.kind_unknown");
    let nothing = UserId::new().0.to_string();
    harness
        .send(reporter.signed(report("social.comment", &nothing, "spam")))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(reporter.anonymous(report("social.comment", &id, "spam")))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn a_held_comment_approved_by_staff_is_shown_and_its_author_told() {
    // The mail goes through the relay, and another test's relay over a shared database would
    // send it with that test's recorder, so this test has a database of its own.
    let Some(harness) = Harness::alone("moderation_told").await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let subscribe = post(
        "/v1/notifications/subscriptions",
        json!({ "kind": "moderation.decision", "channel": "email" }),
    );
    harness
        .send(author.signed(subscribe))
        .await
        .expect(StatusCode::CREATED);

    let held = comment_on(&harness, &author, owner.user, &format!("Odd {FLAGGED}"))
        .await
        .expect(StatusCode::CREATED);
    let id = held.body["comment_id"].as_str().unwrap().to_owned();
    let entry = queued(&harness, &staff, &id)
        .await
        .expect("a held comment waits in the queue");
    assert_eq!(
        (entry["reason"].as_str(), entry["score"].as_f64()),
        (Some("check"), Some(1.0))
    );
    assert_eq!(entry["author_id"], json!(author.user));

    let decided = decide(&harness, &staff, &entry, "approve").await;
    assert_eq!(decided["state"], "approved");
    assert_eq!(
        comments_seen(&harness, None, owner.user).await,
        [format!("Odd {FLAGGED}")]
    );
    let told = notices(&harness, &author).await;
    assert_eq!(told[0]["kind"], "moderation.decision");
    assert_eq!(told[0]["payload"]["decision"], "approved");
    let mailed = harness
        .mail
        .last_to(&author.email)
        .expect("the author asked to be told by mail");
    assert!(mailed.text.contains("approved"), "{}", mailed.text);

    let path = format!(
        "/v1/moderation/staff/queue/{}/decide",
        entry["entry_id"].as_str().unwrap()
    );
    harness
        .send(staff.signed(post(&path, json!({ "decision": "remove" }))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn a_held_comment_removed_by_staff_is_deleted_where_it_lives() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let held = comment_on(&harness, &author, owner.user, &format!("Bad {FLAGGED}"))
        .await
        .expect(StatusCode::CREATED);
    let id = held.body["comment_id"].as_str().unwrap().to_owned();

    let entry = queued(&harness, &staff, &id)
        .await
        .expect("a held comment waits in the queue");
    assert_eq!(
        decide(&harness, &staff, &entry, "remove").await["state"],
        "removed"
    );
    assert!(
        comments_seen(&harness, Some(&author), owner.user)
            .await
            .is_empty(),
        "the comment is gone for its author too"
    );
    let path = format!("/v1/social/comments/{id}");
    harness
        .send(author.signed(delete(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn a_held_profile_approved_by_staff_is_shown_and_a_removed_one_loses_its_words() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let shown = harness.person().await;
    let removed = harness.person().await;
    for person in [&shown, &removed] {
        let held = write_profile(&harness, person, true, &format!("Bio {FLAGGED}"))
            .await
            .expect(StatusCode::OK);
        assert_eq!(held.body["state"], "held");
    }

    let entry = queued(&harness, &staff, &shown.user.0.to_string())
        .await
        .expect("the held profile waits");
    assert_eq!(entry["kind"], "social.profile");
    decide(&harness, &staff, &entry, "approve").await;
    let path = format!("/v1/social/profiles/{}", handle_of(&shown));
    let read = harness
        .send(Person::stranger().anonymous(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["state"], "shown");

    let entry = queued(&harness, &staff, &removed.user.0.to_string())
        .await
        .expect("the held profile waits");
    decide(&harness, &staff, &entry, "remove").await;
    let own = harness
        .send(removed.signed(get("/v1/social/profile")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (own.body["display_name"].as_str(), own.body["bio"].as_str()),
        (Some(handle_of(&removed).as_str()), Some(""))
    );
}

#[tokio::test]
async fn a_decision_is_refused_when_malformed_or_unknown() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let path = format!("/v1/moderation/staff/queue/{}/decide", UserId::new().0);
    let malformed = harness
        .send(staff.signed(post(&path, json!({ "decision": "maybe" }))))
        .await;
    assert_eq!(
        malformed
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed")
            .body["params"]["field"],
        "decision"
    );
    harness
        .send(staff.signed(post(&path, json!({ "decision": "approve" }))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn staff_routes_are_refused_to_anyone_without_staff_rights_and_a_passkey() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let by_link = harness.person().await;
    assert!(
        harness
            .service
            .accounts
            .set_staff(&by_link.email, true)
            .await
            .unwrap()
    );
    let some = UserId::new().0;
    let routes = [
        ("queue", get("/v1/moderation/staff/queue")),
        (
            "decide",
            post(
                &format!("/v1/moderation/staff/queue/{some}/decide"),
                json!({ "decision": "approve" }),
            ),
        ),
        (
            "reports",
            get(&format!(
                "/v1/moderation/staff/reports?kind=social.comment&target_id={some}"
            )),
        ),
        ("takedowns", get("/v1/moderation/staff/takedowns")),
        (
            "decide a takedown",
            post(
                &format!("/v1/moderation/staff/takedowns/{some}/decide"),
                json!({ "upheld": true }),
            ),
        ),
        (
            "mark a court action",
            post(
                &format!("/v1/moderation/staff/takedowns/{some}/court-action"),
                json!(null),
            ),
        ),
        (
            "mark a counter-notice sent on",
            post(
                &format!("/v1/moderation/staff/takedowns/{some}/forwarded"),
                json!(null),
            ),
        ),
    ];
    for (path, call) in routes {
        let refused = harness.send(person.signed(call)).await;
        assert_eq!(
            (refused.status, refused.code()),
            (StatusCode::FORBIDDEN, "request.not_allowed"),
            "{path}"
        );
    }
    let signed_by_link = harness
        .send(by_link.signed(get("/v1/moderation/staff/queue")))
        .await;
    signed_by_link.refused(StatusCode::FORBIDDEN, "request.not_allowed");
    let anonymous = harness
        .send(person.anonymous(get("/v1/moderation/staff/queue")))
        .await;
    anonymous.refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
}

#[tokio::test]
async fn a_staff_read_is_written_to_the_authors_access_log() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let held = comment_on(&harness, &author, owner.user, &format!("Text {FLAGGED}"))
        .await
        .expect(StatusCode::CREATED);
    queued(&harness, &staff, held.body["comment_id"].as_str().unwrap())
        .await
        .expect("the comment waits");

    let log = harness
        .send(author.signed(get("/v1/accounts/access-log")))
        .await
        .expect(StatusCode::OK);
    let entries = log.body["items"].as_array().unwrap();
    assert!(
        entries
            .iter()
            .any(|entry| entry["actor"] == "staff" && entry["action"] == "read a held text"),
        "{}",
        log.body
    );
}

/// A copyright notice with everything 512(c)(3) asks for.
fn notice_body(kind: &str, target: &str, email: &str) -> Value {
    json!({
        "kind": kind,
        "target_id": target,
        "work": "The painting on my site",
        "claimant_name": "A. Painter",
        "claimant_address": "1 Easel Row, Dayton, OH 45402",
        "claimant_phone": "+1 937 555 0100",
        "claimant_email": email,
        "good_faith": true,
        "accurate": true,
        "signature": "A. Painter",
    })
}

fn notice(kind: &str, target: &str, email: &str) -> crate::harness::Call {
    post("/v1/moderation/takedowns", notice_body(kind, target, email))
}

/// A counter-notice with everything 512(g)(3) asks for.
fn counter_body() -> Value {
    json!({
        "name": "Ada Author",
        "address": "9 Quill Lane, Columbus, OH 43004",
        "phone": "+1 614 555 0199",
        "mistake": true,
        "consent": true,
        "signature": "Ada Author",
    })
}

/// A comment, and the notice a stranger sent about it.
async fn noticed(harness: &Harness, owner: &Person, author: &Person) -> (String, String) {
    let comment = comment_on(harness, author, owner.user, "Copied words")
        .await
        .expect(StatusCode::CREATED);
    let id = comment.body["comment_id"].as_str().unwrap().to_owned();
    let filed = harness
        .send(Person::stranger().anonymous(notice("social.comment", &id, "painter@example.com")))
        .await;
    let takedown = filed.expect(StatusCode::ACCEPTED).body["takedown_id"]
        .as_str()
        .unwrap()
        .to_owned();
    harness.deliver().await;
    (id, takedown)
}

/// Decide a copyright notice, and carry the decision out where the text lives.
async fn decide_takedown(harness: &Harness, staff: &Person, takedown: &str, upheld: bool) -> Value {
    let path = format!("/v1/moderation/staff/takedowns/{takedown}/decide");
    let decided = harness
        .send(staff.signed(post(&path, json!({ "upheld": upheld }))))
        .await
        .expect(StatusCode::OK)
        .body;
    harness.deliver().await;
    decided
}

/// The state a comment is kept in where it lives, if it is kept at all.
async fn comment_state(harness: &Harness, comment: &str) -> Option<String> {
    let mut admin = harness.database.admin().await;
    sqlx::query_scalar("SELECT state FROM social.comments WHERE comment_id = $1::uuid")
        .bind(comment)
        .fetch_optional(&mut admin)
        .await
        .expect("a comment can be read by the database's owner")
}

#[tokio::test]
async fn a_copyright_notice_needs_no_account_tells_the_author_and_hides_the_text_until_staff_uphold_it()
 {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let (comment, takedown) = noticed(&harness, &owner, &author).await;

    assert!(comments_seen(&harness, None, owner.user).await.is_empty());
    let entry = queued(&harness, &staff, &comment)
        .await
        .expect("the noticed text waits");
    assert_eq!(entry["reason"], "takedown");
    let found = takedown_listed(&harness, &staff, &takedown)
        .await
        .expect("staff read the notice");
    assert_eq!(
        (
            found["state"].as_str(),
            found["author_id"].clone(),
            found["claimant_address"].as_str()
        ),
        (
            Some("received"),
            json!(author.user),
            Some("1 Easel Row, Dayton, OH 45402")
        )
    );

    let told = notices(&harness, &author).await;
    assert_eq!(told[0]["kind"], "moderation.copyright_notice");
    let payload = &told[0]["payload"];
    assert_eq!(
        (
            payload["takedown_id"].as_str(),
            payload["claimant_name"].as_str()
        ),
        (Some(takedown.as_str()), Some("A. Painter"))
    );
    let path = format!("/v1/moderation/takedowns/{takedown}");
    let read = harness
        .send(author.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (
            read.body["claimant_name"].as_str(),
            read.body["work"].as_str()
        ),
        (Some("A. Painter"), Some("The painting on my site"))
    );
    for shown in [payload, &read.body] {
        for private in ["claimant_email", "claimant_address", "claimant_phone"] {
            assert!(shown.get(private).is_none(), "{private} in {shown}");
        }
    }
    harness
        .send(owner.signed(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");

    let decided = decide_takedown(&harness, &staff, &takedown, true).await;
    assert_eq!(decided["state"], "upheld");
    assert!(decided["upheld_at"].is_string());
    assert!(
        comments_seen(&harness, None, owner.user).await.is_empty(),
        "an upheld notice keeps the text hidden"
    );
    assert_eq!(
        comment_state(&harness, &comment).await.as_deref(),
        Some("hidden"),
        "an upheld notice hides the text rather than deleting it"
    );
    assert_eq!(
        notices(&harness, &author).await[0]["payload"]["decision"],
        "hidden"
    );
    assert!(
        queued(&harness, &staff, &comment).await.is_none(),
        "the queue entry is settled with the notice"
    );
    let decide = format!("/v1/moderation/staff/takedowns/{takedown}/decide");
    harness
        .send(staff.signed(post(&decide, json!({ "upheld": true }))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn a_counter_notice_is_sent_on_to_the_claimant_and_the_text_is_shown_again_on_its_day() {
    let Some(harness) = Harness::alone("moderation_countered").await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let (comment, takedown) = noticed(&harness, &owner, &author).await;
    decide_takedown(&harness, &staff, &takedown, true).await;
    let counter = format!("/v1/moderation/takedowns/{takedown}/counter-notice");

    harness
        .send(owner.signed(post(&counter, counter_body())))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let mut unaffirmed = counter_body();
    unaffirmed["mistake"] = json!(false);
    let refused = harness
        .send(author.signed(post(&counter, unaffirmed)))
        .await
        .refused(
            StatusCode::UNPROCESSABLE_ENTITY,
            "moderation.statement_unaffirmed",
        );
    assert_eq!(refused.body["params"]["field"], "mistake");
    let mut unnamed = counter_body();
    unnamed["name"] = json!(" ");
    let refused = harness
        .send(author.signed(post(&counter, unnamed)))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
    assert_eq!(refused.body["params"]["field"], "name");
    let countered = harness
        .send(author.signed(post(&counter, counter_body())))
        .await
        .expect(StatusCode::ACCEPTED);
    assert_eq!(countered.body["state"], "countered");
    assert!(countered.body["restore_after"].is_string());
    harness
        .send(author.signed(post(&counter, counter_body())))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(author.anonymous(post(&counter, counter_body())))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");

    harness.deliver().await;
    let sent = harness
        .mail
        .last_to("painter@example.com")
        .expect("the counter-notice is sent on to the claimant");
    assert!(sent.subject.contains(&takedown), "{}", sent.subject);
    for given in [
        "Ada Author",
        "9 Quill Lane, Columbus, OH 43004",
        "+1 614 555 0199",
    ] {
        assert!(sent.text.contains(given), "{given} in {}", sent.text);
    }
    let found = takedown_listed(&harness, &staff, &takedown)
        .await
        .expect("a countered notice is listed");
    assert_eq!(
        (found["state"].as_str(), found["counter_name"].as_str()),
        (Some("countered"), Some("Ada Author"))
    );
    assert!(found["forwarded_at"].is_string());

    harness.service.moderation.sweep().await.unwrap();
    harness.deliver().await;
    assert!(
        comments_seen(&harness, None, owner.user).await.is_empty(),
        "the text stays hidden until its day"
    );
    let mut admin = harness.database.admin().await;
    sqlx::query("UPDATE moderation.takedowns SET restore_after = now() - interval '1 minute' WHERE takedown_id = $1::uuid")
        .bind(&takedown)
        .execute(&mut admin)
        .await
        .expect("a notice's day can be set by the database's owner");
    harness.service.moderation.sweep().await.unwrap();
    harness.deliver().await;
    assert_eq!(
        comments_seen(&harness, None, owner.user).await,
        ["Copied words"]
    );
    assert_eq!(
        comment_state(&harness, &comment).await.as_deref(),
        Some("shown")
    );
    assert_eq!(
        notices(&harness, &author).await[0]["payload"]["decision"],
        "restored"
    );
    let read = harness
        .send(author.signed(get(&format!("/v1/moderation/takedowns/{takedown}"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(read.body["state"], "restored");
}

#[tokio::test]
async fn with_no_mail_provider_staff_send_a_counter_notice_on_and_a_court_action_keeps_the_text_hidden()
 {
    let Some(harness) = Harness::alone("moderation_unsent").await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let (_, takedown) = noticed(&harness, &owner, &author).await;
    let harness = harness.reopened(|config| config.mail = Mail::Off).await;

    let counter = format!("/v1/moderation/takedowns/{takedown}/counter-notice");
    harness
        .send(author.signed(post(&counter, counter_body())))
        .await
        .expect(StatusCode::ACCEPTED);
    harness.deliver().await;
    let waiting = takedown_listed(&harness, &staff, &takedown)
        .await
        .expect("a countered notice is listed");
    assert_eq!(waiting["forwarded_at"], Value::Null);
    let forwarded = format!("/v1/moderation/staff/takedowns/{takedown}/forwarded");
    let marked = harness
        .send(staff.signed(post(&forwarded, json!(null))))
        .await
        .expect(StatusCode::OK);
    assert!(marked.body["forwarded_at"].is_string());
    harness
        .send(staff.signed(post(&forwarded, json!(null))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");

    let court = format!("/v1/moderation/staff/takedowns/{takedown}/court-action");
    let marked = harness
        .send(staff.signed(post(&court, json!(null))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (
            marked.body["state"].as_str(),
            marked.body["restore_after"].clone()
        ),
        (Some("in_court"), Value::Null)
    );
    assert!(marked.body["court_action_at"].is_string());
    harness
        .send(staff.signed(post(&court, json!(null))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    assert_eq!(
        notices(&harness, &author).await[0]["kind"],
        "moderation.copyright_court"
    );
    harness.service.moderation.sweep().await.unwrap();
    harness.deliver().await;
    assert!(comments_seen(&harness, None, owner.user).await.is_empty());

    decide_takedown(&harness, &staff, &takedown, false).await;
    assert_eq!(
        comments_seen(&harness, None, owner.user).await,
        ["Copied words"],
        "a rejected notice shows the text again"
    );
    assert_eq!(
        notices(&harness, &author).await[0]["payload"]["decision"],
        "approved"
    );
}

#[tokio::test]
async fn three_upheld_notices_end_an_authors_posting() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    // Each notice names a new comment, so the author still posts after one and two.
    for _v in 0..3 {
        let (_, takedown) = noticed(&harness, &owner, &author).await;
        decide_takedown(&harness, &staff, &takedown, true).await;
    }
    comment_on(&harness, &author, owner.user, "More words")
        .await
        .refused(StatusCode::FORBIDDEN, "moderation.posting_ended");
}

#[tokio::test]
async fn a_copyright_notice_is_refused_when_malformed_about_nothing_or_sent_too_often() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let comment = comment_on(&harness, &author, owner.user, "Some words")
        .await
        .expect(StatusCode::CREATED);
    let id = comment.body["comment_id"].as_str().unwrap().to_owned();
    let claimant = Person::stranger();

    let no_address = harness
        .send(claimant.anonymous(notice("social.comment", &id, "nobody")))
        .await;
    assert_eq!(
        no_address
            .refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed")
            .body["params"]["field"],
        "claimant_email"
    );
    let nothing = UserId::new().0.to_string();
    harness
        .send(claimant.anonymous(notice("social.comment", &nothing, "a@b.example")))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(claimant.anonymous(notice("lists.deck", &id, "a@b.example")))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "moderation.kind_unknown");
    for _v in 0..2 {
        harness
            .send(claimant.anonymous(notice("social.comment", &id, "a@b.example")))
            .await
            .expect(StatusCode::ACCEPTED);
    }
    let limited = harness
        .send(claimant.anonymous(notice("social.comment", &id, "a@b.example")))
        .await;
    limited.refused(StatusCode::TOO_MANY_REQUESTS, "request.rate_limited");

    let other = Person::stranger();
    for (field, empty) in [
        ("claimant_address", json!(" ")),
        ("claimant_phone", json!("")),
        ("signature", json!(" ")),
        ("good_faith", json!(false)),
        ("accurate", json!(false)),
    ] {
        let mut body = notice_body("social.comment", &id, "a@b.example");
        body[field] = empty;
        let refused = harness
            .send(other.anonymous(post("/v1/moderation/takedowns", body)))
            .await;
        let code = if matches!(field, "good_faith" | "accurate") {
            "moderation.statement_unaffirmed"
        } else {
            "request.field_malformed"
        };
        assert_eq!(
            refused.refused(StatusCode::UNPROCESSABLE_ENTITY, code).body["params"]["field"],
            field
        );
    }
}

#[tokio::test]
async fn a_takedown_decision_is_refused_for_a_notice_that_is_not_there() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let path = format!("/v1/moderation/staff/takedowns/{}/decide", UserId::new().0);
    harness
        .send(staff.signed(post(&path, json!({ "upheld": true }))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let malformed = harness
        .send(staff.signed(post(&path, json!({ "upheld": "yes" }))))
        .await;
    malformed.refused(StatusCode::UNPROCESSABLE_ENTITY, "request.body_malformed");
}

#[tokio::test]
async fn erasing_an_account_takes_its_blocks_and_leaves_its_reports_and_notices_without_its_name() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let reporter = harness.person().await;
    let comment = comment_on(&harness, &owner, owner.user, "Owner's words")
        .await
        .expect(StatusCode::CREATED);
    let reported = comment.body["comment_id"].as_str().unwrap().to_owned();
    harness
        .send(reporter.signed(report("social.comment", &reported, "spam")))
        .await
        .expect(StatusCode::ACCEPTED);
    let block = format!("/v1/moderation/blocks/{}", owner.user.0);
    harness
        .send(reporter.signed(put(&block, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    let (_, takedown) = noticed(&harness, &owner, &author).await;
    let counter = format!("/v1/moderation/takedowns/{takedown}/counter-notice");
    harness
        .send(author.signed(post(&counter, counter_body())))
        .await
        .expect(StatusCode::ACCEPTED);

    for person in [&reporter, &author] {
        let erase = post("/v1/accounts/erasure", json!({ "email": person.email }));
        harness
            .send(person.signed(erase))
            .await
            .expect(StatusCode::NO_CONTENT);
    }

    let mut admin = harness.database.admin().await;
    let blocks: i64 =
        sqlx::query_scalar("SELECT count(*) FROM moderation.blocks WHERE blocker_id = $1")
            .bind(reporter.user.0)
            .fetch_one(&mut admin)
            .await
            .unwrap();
    assert_eq!(blocks, 0);
    let reports = format!("/v1/moderation/staff/reports?kind=social.comment&target_id={reported}");
    let listed = harness
        .send(staff.signed(get(&reports)))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        (
            listed.body["items"][0]["reporter_id"].clone(),
            listed.body["items"].as_array().unwrap().len()
        ),
        (Value::Null, 1)
    );
    let kept = takedown_listed(&harness, &staff, &takedown)
        .await
        .expect("the claimant's notice stays");
    for field in [
        "author_id",
        "counter_name",
        "counter_address",
        "counter_phone",
    ] {
        assert_eq!(kept[field], Value::Null, "{field}");
    }
}

/// How many of an account's first texts the check has passed, which is what ends the
/// classifier's attention.
async fn checked_texts(harness: &Harness, person: &Person) -> i64 {
    let mut admin = harness.database.admin().await;
    sqlx::query_scalar(
        "SELECT count(*) FROM moderation.review_queue WHERE author_id = $1 AND state = 'approved'",
    )
    .bind(person.user.0)
    .fetch_one(&mut admin)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_write_refused_after_the_check_leaves_no_queue_entry_and_uses_up_no_checked_text() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let author = harness.person().await;
    let moderation = &harness.service.moderation;
    // The gate writes into the outbox of the area whose transaction it is handed.
    let social = harness.role("riffle_social");
    let (passed, held) = (UserId::new().0, UserId::new().0);

    let mut refused = social.begin().await.unwrap();
    let passes = moderation
        .gate(
            &mut refused,
            author.user,
            "social.comment",
            passed,
            "A first remark",
        )
        .await
        .unwrap();
    let holds = moderation
        .gate(&mut refused, author.user, "social.comment", held, FLAGGED)
        .await
        .unwrap();
    assert_eq!((passes, holds), (Visibility::Shown, Visibility::Held));
    refused.rollback().await.unwrap();
    harness.deliver().await;
    assert_eq!(checked_texts(&harness, &author).await, 0);
    assert!(queued(&harness, &staff, &held.to_string()).await.is_none());

    let mut written = social.begin().await.unwrap();
    moderation
        .gate(
            &mut written,
            author.user,
            "social.comment",
            passed,
            "A first remark",
        )
        .await
        .unwrap();
    moderation
        .gate(&mut written, author.user, "social.comment", held, FLAGGED)
        .await
        .unwrap();
    written.commit().await.unwrap();
    assert!(queued(&harness, &staff, &held.to_string()).await.is_some());
    assert_eq!(checked_texts(&harness, &author).await, 1);
}

#[tokio::test]
async fn a_decision_that_fails_part_way_changes_nothing() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let author = harness.person().await;
    // A text of a kind no area holds: the decision is refused after the entry is decided,
    // and everything it did is undone with it.
    let (entry, target) = (UserId::new().0, UserId::new().0);
    let mut admin = harness.database.admin().await;
    sqlx::query(
        "INSERT INTO moderation.review_queue (entry_id, kind, target_id, author_id, text, reason) \
         VALUES ($1, 'nowhere.thing', $2, $3, 'Lost words', 'reports')",
    )
    .bind(entry)
    .bind(target)
    .bind(author.user.0)
    .execute(&mut admin)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO moderation.reports (report_id, reporter_id, kind, target_id, author_id, reason, \
             text_reported, weight) VALUES ($1, $2, 'nowhere.thing', $3, $4, 'spam', 'Lost words', 5)",
    )
    .bind(UserId::new().0)
    .bind(UserId::new().0)
    .bind(target)
    .bind(author.user.0)
    .execute(&mut admin)
    .await
    .unwrap();

    let path = format!("/v1/moderation/staff/queue/{entry}/decide");
    harness
        .send(staff.signed(post(&path, json!({ "decision": "remove" }))))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "moderation.kind_unknown");
    assert!(
        queued(&harness, &staff, &target.to_string())
            .await
            .is_some(),
        "the entry still waits"
    );
    let open: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM moderation.reports WHERE target_id = $1 AND resolved_at IS NULL",
    )
    .bind(target)
    .fetch_one(&mut admin)
    .await
    .unwrap();
    assert_eq!(open, 1, "the report is still open");
    assert!(notices(&harness, &author).await.is_empty());

    sqlx::query("DELETE FROM moderation.review_queue WHERE entry_id = $1")
        .bind(entry)
        .execute(&mut admin)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_decision_sent_again_with_its_key_answers_the_same_and_does_nothing_more() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let held = comment_on(&harness, &author, owner.user, &format!("Again {FLAGGED}"))
        .await
        .expect(StatusCode::CREATED);
    let entry = queued(&harness, &staff, held.body["comment_id"].as_str().unwrap())
        .await
        .expect("a held comment waits in the queue");
    let path = format!(
        "/v1/moderation/staff/queue/{}/decide",
        entry["entry_id"].as_str().unwrap()
    );
    let decision = || {
        staff
            .signed(post(&path, json!({ "decision": "approve" })))
            .header("Idempotency-Key", "approve-once")
    };

    let first = harness.send(decision()).await.expect(StatusCode::OK);
    let again = harness.send(decision()).await.expect(StatusCode::OK);
    assert_eq!(first.body, again.body);
    assert_eq!(notices(&harness, &author).await.len(), 1);
}

#[tokio::test]
async fn the_age_of_the_oldest_waiting_text_can_be_read_by_anyone() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let held = comment_on(&harness, &author, owner.user, &format!("Late {FLAGGED}"))
        .await
        .expect(StatusCode::CREATED);
    let entry = queued(&harness, &staff, held.body["comment_id"].as_str().unwrap())
        .await
        .expect("a held comment waits in the queue");
    let mut admin = harness.database.admin().await;
    sqlx::query(
        "UPDATE moderation.review_queue SET created_at = now() - interval '8 days' WHERE entry_id = $1",
    )
    .bind(uuid::Uuid::parse_str(entry["entry_id"].as_str().unwrap()).unwrap())
    .execute(&mut admin)
    .await
    .unwrap();

    let moderation = &harness.service.moderation;
    let oldest = moderation.oldest_waiting().await.unwrap();
    assert!(
        oldest.is_some_and(|age| age > QUEUE_OBJECTIVE),
        "{oldest:?}"
    );
    let wait = harness
        .send(Person::stranger().anonymous(get("/v1/moderation/wait")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(wait.body["objective_seconds"], 7 * 24 * 3600);
    assert!(
        wait.body["oldest_seconds"]
            .as_i64()
            .is_some_and(|seconds| seconds >= 8 * 24 * 3600),
        "anyone reads how long the oldest held text has waited: {}",
        wait.body
    );
    decide(&harness, &staff, &entry, "approve").await;
    let oldest = moderation.oldest_waiting().await.unwrap();
    assert!(oldest.is_none_or(|age| age < QUEUE_OBJECTIVE), "{oldest:?}");
}

#[tokio::test]
async fn staff_hide_a_handle_at_once_for_someone_who_is_not_a_user() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (staff, person) = (harness.staff().await, harness.person().await);
    let handle = format!("Hidden{}", uuid::Uuid::now_v7().simple());
    let hide = || {
        post(
            &format!("/v1/moderation/staff/handles/{handle}/hide"),
            json!(null),
        )
    };
    harness
        .send(person.signed(hide()))
        .await
        .refused(StatusCode::FORBIDDEN, "request.not_allowed");
    for _v in 0..2 {
        harness
            .send(staff.signed(hide()))
            .await
            .expect(StatusCode::NO_CONTENT);
    }
    let mut admin = harness.database.admin().await;
    let hidden: i64 =
        sqlx::query_scalar("SELECT count(*) FROM moderation.hidden_handles WHERE handle = $1")
            .bind(&handle)
            .fetch_one(&mut admin)
            .await
            .unwrap();
    assert_eq!(hidden, 1);
}

#[tokio::test]
async fn decisions_reports_and_settled_notices_are_kept_three_years_and_open_ones_stay() {
    let Some(harness) = Harness::alone("moderation_kept").await else {
        return;
    };
    let author = harness.person().await;
    let mut admin = harness.database.admin().await;
    let ages = [
        ("old", "now() - interval '3 years 1 day'"),
        ("recent", "now() - interval '2 years'"),
    ];
    for (age, at) in ages {
        let statements = [
            format!(
                "INSERT INTO moderation.review_queue (entry_id, kind, target_id, author_id, text, reason, state, decided_at) \
                 VALUES (gen_random_uuid(), 'social.comment', gen_random_uuid(), $1, '{age} decided', 'check', 'removed', {at})"
            ),
            format!(
                "INSERT INTO moderation.review_queue (entry_id, kind, target_id, author_id, text, reason, created_at) \
                 VALUES (gen_random_uuid(), 'social.comment', gen_random_uuid(), $1, '{age} pending', 'check', {at})"
            ),
            format!(
                "INSERT INTO moderation.reports (report_id, kind, target_id, author_id, reason, text_reported, weight, created_at, resolved_at, upheld) \
                 VALUES (gen_random_uuid(), 'social.comment', gen_random_uuid(), $1, 'spam', '{age} resolved', 1, {at}, {at}, true)"
            ),
            format!(
                "INSERT INTO moderation.reports (report_id, kind, target_id, author_id, reason, text_reported, weight, created_at) \
                 VALUES (gen_random_uuid(), 'social.comment', gen_random_uuid(), $1, 'spam', '{age} open', 1, {at})"
            ),
            format!(
                "INSERT INTO moderation.takedowns (takedown_id, kind, target_id, author_id, claimant_name, claimant_email, work, \
                     claimant_address, claimant_phone, signature, received_at, state, upheld_at, decided_at) \
                 VALUES (gen_random_uuid(), 'social.comment', gen_random_uuid(), $1, 'A Claimant', 'claimant@example.com', \
                     '{age} upheld', '1 Main St', '555-0100', 'A Claimant', {at}, 'upheld', {at}, {at})"
            ),
            format!(
                "INSERT INTO moderation.takedowns (takedown_id, kind, target_id, author_id, claimant_name, claimant_email, work, \
                     claimant_address, claimant_phone, signature, received_at, state, court_action_at) \
                 VALUES (gen_random_uuid(), 'social.comment', gen_random_uuid(), $1, 'A Claimant', 'claimant@example.com', \
                     '{age} in court', '1 Main St', '555-0100', 'A Claimant', {at}, 'in_court', {at})"
            ),
        ];
        for statement in statements {
            sqlx::query(sqlx::AssertSqlSafe(statement))
                .bind(author.user.0)
                .execute(&mut admin)
                .await
                .expect("a record can be written by the database's owner");
        }
    }
    harness.service.moderation.sweep().await.unwrap();

    let left: Vec<String> = sqlx::query_scalar(
        "SELECT text FROM moderation.review_queue WHERE author_id = $1 \
         UNION ALL SELECT text_reported FROM moderation.reports WHERE author_id = $1 \
         UNION ALL SELECT work FROM moderation.takedowns WHERE author_id = $1 \
         ORDER BY 1",
    )
    .bind(author.user.0)
    .fetch_all(&mut admin)
    .await
    .unwrap();
    assert_eq!(
        left,
        [
            "old in court",
            "old open",
            "old pending",
            "recent decided",
            "recent in court",
            "recent open",
            "recent pending",
            "recent resolved",
            "recent upheld",
        ],
        "a decision, a resolved report, and a settled notice go three years on; what is open stays"
    );
}
