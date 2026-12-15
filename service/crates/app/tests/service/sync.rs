//! Sync through its routes: the core's nine cases, each against a service of its own, with
//! devices driven as a host drives them, and what the routes refuse.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode, header};
use http_body_util::BodyExt;
use riffle_core_api::{Answer, Change, EntityDigest, Pulled};
use riffle_core_sync::cases;
use riffle_core_sync::standin::Service;
use riffle_service_kernel::{SpaceId, db};
use riffle_service_outbox::Relay;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};
use tokio::runtime::Handle;
use tower::ServiceExt;

use crate::harness::{Harness, Person, TUNNEL, delete, get, post};

/// The service as a device reaches it: each space a case makes is a person's own space, and
/// every call goes through the routes.
struct OverRoutes {
    harness: Arc<Harness>,
    runtime: Handle,
    people: HashMap<String, Person>,
}

impl OverRoutes {
    /// The person whose space a case's space stands for, signed up the first time it is
    /// named.
    fn person(&mut self, space: &str) -> &Person {
        if !self.people.contains_key(space) {
            let person = self.runtime.block_on(self.harness.person());
            self.people.insert(space.to_owned(), person);
        }
        &self.people[space]
    }

    fn space(&mut self, space: &str) -> SpaceId {
        SpaceId::from(self.person(space).user)
    }

    fn get(&mut self, space: &str, path: &str) -> crate::harness::Reply {
        let path = format!("/v1/sync/{}{path}", self.space(space));
        let call = self.person(space).signed(get(&path));
        self.runtime.block_on(self.harness.send(call))
    }
}

impl Service for OverRoutes {
    fn push(&mut self, changes: &[Change]) -> Vec<Answer> {
        let Some(first) = changes.first() else {
            return Vec::new();
        };
        let named = first.space_id.clone();
        let space = self.space(&named);
        let changes: Vec<Change> = changes
            .iter()
            .map(|change| Change {
                space_id: space.to_string(),
                ..change.clone()
            })
            .collect();
        let path = format!("/v1/sync/{space}/changes");
        let call = self
            .person(&named)
            .signed(post(&path, json!({ "changes": changes })));
        let reply = self.runtime.block_on(self.harness.send(call));
        // Erasure ends every session, so a host whose push is refused as signed out sends
        // nothing more and asks what it lacks, which is where it learns of the erasure.
        if reply.status == StatusCode::UNAUTHORIZED {
            return Vec::new();
        }
        let reply = reply.expect(StatusCode::OK);
        serde_json::from_value(reply.body["answers"].clone())
            .expect("answers in the contract's form")
    }

    fn pull(&mut self, space_id: &str, after: u64) -> Pulled {
        let reply = self
            .get(space_id, &format!("/changes?after={after}"))
            .expect(StatusCode::OK);
        serde_json::from_value(reply.body).expect("a pull in the contract's form")
    }

    fn snapshot(&mut self, space_id: &str) -> Pulled {
        let reply = self
            .get(space_id, "/changes?snapshot=1")
            .expect(StatusCode::OK);
        serde_json::from_value(reply.body).expect("a snapshot in the contract's form")
    }

    fn digests(&mut self, space_id: &str, number: u64) -> Option<Vec<EntityDigest>> {
        let reply = self.get(space_id, "/digests");
        if reply.status == StatusCode::GONE || reply.body["number"] != json!(number) {
            return None;
        }
        let reply = reply.expect(StatusCode::OK);
        Some(
            serde_json::from_value(reply.body["entities"].clone())
                .expect("digests in the contract's form"),
        )
    }

    fn expire_tombstones(&mut self, space_id: &str) {
        let space = self.space(space_id);
        let later = OffsetDateTime::now_utc() + Duration::seconds(1);
        self.runtime
            .block_on(self.harness.service.changes.forget(Some(space), later))
            .expect("deletions can be let go");
    }

    fn require_client(&mut self, minimum: &str) {
        self.harness.service.changes.require_client(minimum);
    }

    fn erase(&mut self, space_id: &str) {
        let user = self.person(space_id).user;
        self.runtime
            .block_on(self.harness.service.accounts.erase_account(user))
            .expect("the account is erased");
    }
}

/// A change as a device sends it: sealed when no fields are given, readable otherwise.
pub fn change(
    person: &Person,
    entity: &str,
    row_id: &str,
    operation: &str,
    fields: Option<Value>,
) -> Value {
    static NEXT: AtomicU32 = AtomicU32::new(1);
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let (key_id, payload) = match fields {
        Some(fields) => (Value::Null, json!(fields.to_string())),
        None => (json!("key-1"), json!("c2VhbGVk")),
    };
    json!({
        "change_id": format!("change-{number}-{}", std::process::id()),
        "space_id": SpaceId::from(person.user).to_string(),
        "entity": entity, "row_id": row_id, "operation": operation,
        "key_id": key_id, "payload": payload,
        "protocol_version": 1, "client_version": "1.0.0", "core_version": "1.0.0",
    })
}

/// Send changes from a person's device, and the answer to each.
pub async fn push(harness: &Harness, person: &Person, changes: &[Value]) -> Vec<Value> {
    let path = format!("/v1/sync/{}/changes", SpaceId::from(person.user));
    let reply = harness
        .send(person.signed(post(&path, json!({ "changes": changes }))))
        .await
        .expect(StatusCode::OK);
    reply.body["answers"].as_array().expect("answers").clone()
}

/// Let the service read a kind of row a person syncs.
pub async fn let_read(harness: &Harness, person: &Person, entity: &str) {
    let consent =
        json!({ "purpose": format!("server_readable:{entity}"), "text_version": "2026-12" });
    harness
        .send(person.signed(post("/v1/accounts/consents", consent)))
        .await
        .expect(StatusCode::OK);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_service_passes_every_case_the_core_gives_the_two_halves_of_sync() {
    for (name, case) in cases::all::<OverRoutes>() {
        let Some(harness) = Harness::start().await else {
            return;
        };
        let mut service = OverRoutes {
            harness: Arc::new(harness),
            runtime: Handle::current(),
            people: HashMap::new(),
        };
        let ran = tokio::task::spawn_blocking(move || case(&mut service)).await;
        assert!(ran.is_ok(), "the case of {name} fails");
    }
}

#[tokio::test]
async fn a_person_cannot_sync_another_persons_space_or_sync_signed_out() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let (owner, other) = (harness.person().await, harness.person().await);
    let path = format!("/v1/sync/{}/changes?after=0", SpaceId::from(owner.user));
    harness
        .send(other.signed(get(&path)))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    harness
        .send(owner.anonymous(get(&path)))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    harness
        .send(owner.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
}

#[tokio::test]
async fn a_readable_row_is_refused_unless_its_owner_let_the_service_read_its_kind() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let folder = || {
        change(
            &owner,
            "folders",
            "f-1",
            "create",
            Some(json!({ "name": "Trades" })),
        )
    };
    let answers = push(&harness, &owner, &[folder()]).await;
    assert_eq!(
        (answers[0]["kind"].as_str(), answers[0]["code"].as_str()),
        (Some("refused"), Some("sync.not_readable"))
    );
    let_read(&harness, &owner, "folders").await;
    let answers = push(&harness, &owner, &[folder()]).await;
    assert_eq!(answers[0]["kind"], "accepted", "{answers:?}");
    let malformed = change(
        &owner,
        "folders",
        "f-2",
        "create",
        Some(json!({ "parent_id": "f-1" })),
    );
    let answers = push(&harness, &owner, &[malformed]).await;
    assert_eq!(
        answers[0]["code"], "sync.row_malformed",
        "a folder needs a name"
    );
}

#[tokio::test]
async fn a_change_to_a_kind_of_row_the_service_does_not_keep_is_refused_before_any_is_applied() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let space = SpaceId::from(owner.user);
    let change = change(&owner, "secrets", "r-1", "create", None);
    harness
        .send(owner.signed(post(
            &format!("/v1/sync/{space}/changes"),
            json!({ "changes": [change] }),
        )))
        .await
        .refused(StatusCode::UNPROCESSABLE_ENTITY, "sync.entity_unknown");
}

/// The answer to one change, as its kind and its code.
fn answered(answer: &Value) -> (&str, Option<&str>) {
    (answer["kind"].as_str().unwrap(), answer["code"].as_str())
}

/// What the area's outbox holds about a row, oldest first, as a superuser reads it.
async fn events_of(harness: &Harness, area: &str, row_id: &str) -> Vec<Value> {
    let mut admin = harness.database.admin().await;
    sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT payload FROM {area}.outbox WHERE kind = 'sync.row_changed' \
         AND payload->>'row_id' = $1 ORDER BY created_at, event_id"
    )))
    .bind(row_id)
    .fetch_all(&mut admin)
    .await
    .expect("the outbox can be read")
}

#[tokio::test]
async fn a_signed_out_push_is_refused_before_its_body_or_the_database_is_read() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    harness
        .service
        .accounts
        .erase_account(person.user)
        .await
        .expect("the account is erased");
    let path = format!("/v1/sync/{}/changes", SpaceId::from(person.user));
    // Whether the space was erased is not told to a stranger, nor is a body it cannot read.
    for body in [json!({ "changes": [] }), json!("not the body a push takes")] {
        harness
            .send(person.anonymous(post(&path, body)))
            .await
            .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");
    }
    // A device that was away still learns of it when it asks what it lacks.
    let pulled = harness
        .send(person.anonymous(get(&format!(
            "/v1/sync/{}/changes?after=0",
            SpaceId::from(person.user)
        ))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(pulled.body["kind"], "erased");
}

#[tokio::test]
async fn an_accepted_change_tells_the_area_outbox_with_the_fields_only_when_they_may_be_read() {
    let Some(harness) = Harness::alone("sync_outbox").await else {
        return;
    };
    let owner = harness.person().await;
    let_read(&harness, &owner, "folders").await;
    let readable = change(
        &owner,
        "folders",
        "f-open",
        "create",
        Some(json!({ "name": "Trades" })),
    );
    let sealed = change(&owner, "folders", "f-sealed", "create", None);
    let answers = push(&harness, &owner, &[readable, sealed]).await;
    assert!(
        answers.iter().all(|answer| answer["kind"] == "accepted"),
        "{answers:?}"
    );

    let open = events_of(&harness, "lists", "f-open").await;
    assert_eq!(open.len(), 1);
    assert_eq!(open[0]["entity"], "folders");
    assert_eq!(open[0]["fields"]["name"], "Trades");
    let shut = events_of(&harness, "lists", "f-sealed").await;
    assert_eq!(shut.len(), 1);
    assert_eq!(
        shut[0]["fields"],
        Value::Null,
        "the service cannot read a sealed row"
    );
}

#[tokio::test]
async fn a_change_that_would_take_a_space_past_its_quota_is_refused_and_a_smaller_one_is_not() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    // Each sealed row the tests send stands on eight bytes of payload.
    harness.service.changes.hold_spaces_to(16);
    let rows = ["q-1", "q-2", "q-3"].map(|row| change(&owner, "folders", row, "create", None));
    let answers = push(&harness, &owner, &rows).await;
    let kinds: Vec<_> = answers.iter().map(answered).collect();
    assert_eq!(
        kinds,
        [
            ("accepted", None),
            ("accepted", None),
            ("refused", Some("sync.space_full"))
        ]
    );
    let mut gone = change(&owner, "folders", "q-1", "delete", None);
    gone["base_version"] = json!(1);
    gone["key_id"] = Value::Null;
    gone["payload"] = Value::Null;
    let again = change(&owner, "folders", "q-3", "create", None);
    let answers = push(&harness, &owner, &[gone, again]).await;
    assert!(
        answers.iter().all(|answer| answer["kind"] == "accepted"),
        "{answers:?}"
    );
}

#[tokio::test]
async fn taking_back_the_consent_to_read_erases_the_plain_rows_and_a_device_seals_them_again() {
    let Some(harness) = Harness::alone("sync_unseal").await else {
        return;
    };
    let owner = harness.person().await;
    let space = SpaceId::from(owner.user);
    let_read(&harness, &owner, "folders").await;
    let made = change(
        &owner,
        "folders",
        "f-1",
        "create",
        Some(json!({ "name": "Trades" })),
    );
    let mut renamed = change(
        &owner,
        "folders",
        "f-1",
        "update",
        Some(json!({ "name": "Binder" })),
    );
    renamed["base_version"] = json!(1);
    let answers = push(&harness, &owner, &[made, renamed]).await;
    assert!(
        answers.iter().all(|answer| answer["kind"] == "accepted"),
        "{answers:?}"
    );

    harness
        .send(owner.signed(delete("/v1/accounts/consents/server_readable:folders")))
        .await
        .expect(StatusCode::NO_CONTENT);
    let relay = Relay::new(
        harness.role(db::RELAY),
        vec!["accounts"],
        vec![Arc::new(harness.service.changes.clone())],
    );
    // Delivering twice changes nothing more.
    for _ in 0..2 {
        while relay.deliver().await.expect("the relay reads the outbox") > 0 {}
    }

    let mut admin = harness.database.admin().await;
    let plain: i64 = sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM lists.folders WHERE space_id = $1) \
              + (SELECT count(*) FROM lists.change_log WHERE space_id = $1 AND payload IS NOT NULL)",
    )
    .bind(space.0)
    .fetch_one(&mut admin)
    .await
    .unwrap();
    assert_eq!(plain, 0, "no plain copy is left, in the table or the log");
    let told = events_of(&harness, "lists", "f-1").await;
    assert_eq!(
        told.last().unwrap()["fields"],
        Value::Null,
        "whoever copied the row hears it is gone"
    );

    let behind = harness
        .send(owner.signed(get(&format!("/v1/sync/{space}/changes?after=0"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        behind.body["kind"], "resync",
        "a device that missed the changes downloads again"
    );

    let mut sealed = change(&owner, "folders", "f-1", "update", None);
    sealed["base_version"] = json!(2);
    let answers = push(&harness, &owner, &[sealed]).await;
    assert_eq!(answered(&answers[0]), ("accepted", None));
    assert_eq!(answers[0]["version"], 3);
}

#[tokio::test]
async fn the_digests_are_the_cores_over_ids_in_the_order_of_their_bytes() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let ids = ["b-row", "a-row", "é-row", "Z-row"];
    let rows = ids.map(|row| change(&owner, "folders", row, "create", None));
    push(&harness, &owner, &rows).await;
    let path = format!("/v1/sync/{}/digests", SpaceId::from(owner.user));
    let reply = harness
        .send(owner.signed(get(&path)))
        .await
        .expect(StatusCode::OK);
    let theirs: Vec<EntityDigest> = serde_json::from_value(reply.body["entities"].clone()).unwrap();
    let mut ordered = ids.map(|id| (id, 1));
    ordered.sort_by(|one, other| one.0.as_bytes().cmp(other.0.as_bytes()));
    assert_eq!(theirs, [riffle_core_sync::digest("folders", ordered)]);
}

#[tokio::test]
async fn the_stream_tells_a_signed_in_device_each_number_its_space_reaches() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let path = format!("/v1/sync/{}/stream", SpaceId::from(owner.user));
    harness
        .send(owner.anonymous(get(&path)))
        .await
        .refused(StatusCode::UNAUTHORIZED, "request.sign_in_required");

    let cookie = format!(
        "{}={}",
        riffle_service_accounts::SESSION_COOKIE,
        owner.session
    );
    let request = Request::get(&path)
        .extension(ConnectInfo(TUNNEL))
        .header(
            header::USER_AGENT,
            "riffle-service-tests (tests@riffle.test)",
        )
        .header(header::ACCEPT, "text/event-stream")
        .header("sec-fetch-site", "same-origin")
        .header(header::COOKIE, cookie)
        .body(Body::empty())
        .unwrap();
    let response = harness.routes.clone().oneshot(request).await.unwrap();
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers()[header::CONTENT_TYPE],
        "text/event-stream"
    );
    let mut body = response.into_body();

    let answers = push(
        &harness,
        &owner,
        &[change(&owner, "folders", "s-1", "create", None)],
    )
    .await;
    let number = answers[0]["number"].as_u64().unwrap();
    let heard = tokio::time::timeout(std::time::Duration::from_secs(10), async {
        loop {
            let frame = body.frame().await.expect("the stream stays open").unwrap();
            let text = String::from_utf8_lossy(frame.data_ref().unwrap()).into_owned();
            if text.contains("event: number") {
                return text;
            }
        }
    })
    .await
    .expect("the number is told");
    assert!(heard.contains(&format!("data: {number}")), "{heard}");
}

#[tokio::test]
async fn a_superseded_change_is_let_go_with_the_deletions_and_a_device_behind_it_downloads_again() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let owner = harness.person().await;
    let space = SpaceId::from(owner.user);
    let mut renamed = change(&owner, "folders", "f-1", "update", None);
    renamed["base_version"] = json!(1);
    let mut gone = change(&owner, "folders", "f-3", "delete", None);
    gone["base_version"] = json!(1);
    gone["key_id"] = Value::Null;
    gone["payload"] = Value::Null;
    let changes = [
        change(&owner, "folders", "f-1", "create", None),
        renamed,
        change(&owner, "folders", "f-2", "create", None),
        change(&owner, "folders", "f-3", "create", None),
        gone,
    ];
    let answers = push(&harness, &owner, &changes).await;
    assert!(
        answers.iter().all(|answer| answer["kind"] == "accepted"),
        "{answers:?}"
    );
    let latest = answers[4]["number"].as_u64().unwrap();
    assert_eq!(
        logged(&harness, space).await.len(),
        5,
        "every change is kept at first"
    );

    let later = OffsetDateTime::now_utc() + Duration::seconds(1);
    harness
        .service
        .changes
        .forget(Some(space), later)
        .await
        .expect("what is superseded can be let go");
    assert_eq!(
        logged(&harness, space).await,
        [
            ("f-1".to_owned(), "update".to_owned()),
            ("f-2".to_owned(), "create".to_owned())
        ],
        "only each row's latest change stays, and nothing of a deleted row"
    );

    let behind = harness
        .send(owner.signed(get(&format!("/v1/sync/{space}/changes?after=0"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        behind.body["kind"], "resync",
        "a device that missed what was let go downloads again"
    );
    let current = harness
        .send(owner.signed(get(&format!("/v1/sync/{space}/changes?after={latest}"))))
        .await
        .expect(StatusCode::OK);
    assert_eq!(
        current.body["kind"], "changes",
        "a device that has it all goes on"
    );
    let snapshot = harness
        .send(owner.signed(get(&format!("/v1/sync/{space}/changes?snapshot=1"))))
        .await
        .expect(StatusCode::OK);
    let rows: Vec<&str> = snapshot.body["changes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|change| change["row_id"].as_str().unwrap())
        .collect();
    assert_eq!(rows, ["f-1", "f-2"]);
}

/// The row and operation of each change a space's lists area keeps, oldest first.
async fn logged(harness: &Harness, space: SpaceId) -> Vec<(String, String)> {
    let mut admin = harness.database.admin().await;
    sqlx::query_as(
        "SELECT row_id, operation FROM lists.change_log WHERE space_id = $1 ORDER BY number",
    )
    .bind(space.0)
    .fetch_all(&mut admin)
    .await
    .unwrap()
}
