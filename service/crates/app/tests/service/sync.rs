//! Sync through its routes: the core's nine cases, each against a service of its own, with
//! devices driven as a host drives them, and what the routes refuse.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use axum::http::StatusCode;
use riffle_core_api::{Answer, Change, EntityDigest, Pulled};
use riffle_core_sync::cases;
use riffle_core_sync::standin::Service;
use riffle_service_kernel::SpaceId;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};
use tokio::runtime::Handle;

use crate::harness::{Harness, Person, get, post};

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
        let reply = self
            .runtime
            .block_on(self.harness.send(call))
            .expect(StatusCode::OK);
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
