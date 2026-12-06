//! The moderation area: blocks, reports, the review queue, trust levels, and copyright
//! notices, carried out where the text lives through the `Moderated` interface.

use axum::http::StatusCode;
use riffle_service_kernel::{TrustLevel, UserId};
use serde_json::{Value, json};

use crate::harness::{FLAGGED, Harness, Person, delete, get, post, put};
use crate::social::{comment_on, comments_seen, handle_of, public_person, write_profile};

/// The pending queue entry about a thing, read through every page of the queue.
async fn queued(harness: &Harness, staff: &Person, target: &str) -> Option<Value> {
    queued_where(harness, staff, |entry| entry["target_id"] == target).await
}

/// The first pending queue entry that passes a test, read through every page of the queue.
pub async fn queued_where(
    harness: &Harness,
    staff: &Person,
    wanted: impl Fn(&Value) -> bool,
) -> Option<Value> {
    let mut path = "/v1/moderation/staff/queue?page_size=100".to_owned();
    loop {
        let page = harness
            .send(staff.signed(get(&path)))
            .await
            .expect(StatusCode::OK);
        let found = page.body["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| wanted(entry))
            .cloned();
        match (found, page.body["next_page_token"].as_str()) {
            (Some(entry), _) => return Some(entry),
            (None, Some(token)) => {
                path = format!("/v1/moderation/staff/queue?page_size=100&page_token={token}")
            }
            (None, None) => return None,
        }
    }
}

pub async fn decide(harness: &Harness, staff: &Person, entry: &Value, decision: &str) -> Value {
    let path = format!(
        "/v1/moderation/staff/queue/{}/decide",
        entry["entry_id"].as_str().unwrap()
    );
    harness
        .send(staff.signed(post(&path, json!({ "decision": decision }))))
        .await
        .expect(StatusCode::OK)
        .body
}

/// The kinds of notice a person has been sent in the app.
pub async fn notices(harness: &Harness, person: &Person) -> Vec<Value> {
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
    assert_eq!(listed.body, json!([other]));
    harness
        .send(person.signed(delete(&path)))
        .await
        .expect(StatusCode::NO_CONTENT);
    let listed = harness
        .send(person.signed(get("/v1/moderation/blocks")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(listed.body, json!([]));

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
    let weights: Vec<i64> = listed
        .body
        .as_array()
        .unwrap()
        .iter()
        .map(|report| report["weight"].as_i64().unwrap())
        .collect();
    assert_eq!(weights, [3, 1]);
    assert_eq!(listed.body[0]["text_reported"], "Something rude");

    let third = harness.person().await;
    harness
        .send(third.signed(report("social.comment", &id, "other")))
        .await
        .expect(StatusCode::ACCEPTED);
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
    let Some(harness) = Harness::start().await else {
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

fn notice(kind: &str, target: &str, email: &str) -> crate::harness::Call {
    post(
        "/v1/moderation/takedowns",
        json!({
            "kind": kind,
            "target_id": target,
            "claimant_name": "A. Painter",
            "claimant_email": email,
            "work": "The painting on my site",
            "statement": "This comment copies my words.",
        }),
    )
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
    (id, takedown)
}

#[tokio::test]
async fn a_copyright_notice_needs_no_account_and_hides_the_text_until_staff_uphold_it() {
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
    let listed = harness
        .send(staff.signed(get("/v1/moderation/staff/takedowns")))
        .await
        .expect(StatusCode::OK);
    let found = listed
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|notice| notice["takedown_id"] == takedown.as_str())
        .cloned();
    let found = found.expect("staff read the notice");
    assert_eq!(
        (found["state"].as_str(), found["author_id"].clone()),
        (Some("received"), json!(author.user))
    );

    let decide = format!("/v1/moderation/staff/takedowns/{takedown}/decide");
    let decided = harness
        .send(staff.signed(post(&decide, json!({ "upheld": true }))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(decided.body["state"], "upheld");
    assert!(
        comments_seen(&harness, Some(&author), owner.user)
            .await
            .is_empty(),
        "an upheld notice removes the text"
    );
    assert_eq!(
        notices(&harness, &author).await[0]["payload"]["decision"],
        "removed"
    );
    assert!(
        queued(&harness, &staff, &comment).await.is_none(),
        "the queue entry is settled with the notice"
    );
    harness
        .send(staff.signed(post(&decide, json!({ "upheld": false }))))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
}

#[tokio::test]
async fn a_counter_notice_from_the_author_is_kept_and_a_rejected_notice_shows_the_text_again() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let staff = harness.staff().await;
    let owner = public_person(&harness).await;
    let author = harness.person().await;
    let (_, takedown) = noticed(&harness, &owner, &author).await;
    let counter = format!("/v1/moderation/takedowns/{takedown}/counter-notice");
    let statement = json!({ "statement": "These words are my own." });

    harness
        .send(owner.signed(post(&counter, statement.clone())))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    let empty = harness
        .send(author.signed(post(&counter, json!({ "statement": " " }))))
        .await;
    empty.refused(StatusCode::UNPROCESSABLE_ENTITY, "request.field_malformed");
    harness
        .send(author.signed(post(&counter, statement.clone())))
        .await
        .expect(StatusCode::ACCEPTED);
    harness
        .send(author.signed(post(&counter, statement.clone())))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(author.anonymous(post(&counter, statement)))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");

    let listed = harness
        .send(staff.signed(get("/v1/moderation/staff/takedowns")))
        .await
        .expect(StatusCode::OK);
    let found = listed
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|notice| notice["takedown_id"] == takedown.as_str())
        .cloned();
    let found = found.expect("a countered notice still waits");
    assert_eq!(
        (found["state"].as_str(), found["counter_notice"].as_str()),
        (Some("countered"), Some("These words are my own."))
    );

    let decide = format!("/v1/moderation/staff/takedowns/{takedown}/decide");
    harness
        .send(staff.signed(post(&decide, json!({ "upheld": false }))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        comments_seen(&harness, None, owner.user).await,
        ["Copied words"]
    );
    assert_eq!(
        notices(&harness, &author).await[0]["payload"]["decision"],
        "approved"
    );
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
            listed.body[0]["reporter_id"].clone(),
            listed.body.as_array().unwrap().len()
        ),
        (Value::Null, 1)
    );
    let notices = harness
        .send(staff.signed(get("/v1/moderation/staff/takedowns")))
        .await
        .expect(StatusCode::OK);
    let kept = notices
        .body
        .as_array()
        .unwrap()
        .iter()
        .find(|notice| notice["takedown_id"] == takedown.as_str())
        .cloned();
    assert_eq!(
        kept.expect("the claimant's notice stays")["author_id"],
        Value::Null
    );
}
