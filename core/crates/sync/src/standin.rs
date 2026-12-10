//! The service's half of sync as a device sees it, and a stand-in for it that lives in memory.
//!
//! [`Service`] is the contract in `core/contracts/sync/`: what a device may ask, and what
//! it is answered. [`Memory`] follows it with no database and no network, for the tests of
//! the device half. The service's own implementation takes the same trait, so the cases in
//! [`crate::cases`] run against both.

use std::collections::{BTreeMap, BTreeSet};

use riffle_core_api::{
    AcceptedChange, Answer, AnswerKind, Change, Code, EntityDigest, PullKind, Pulled, to_json,
};

use crate::kinds::{CREATE, DELETE};
use crate::{PROTOCOL, digest};

/// The service's half of sync.
pub trait Service {
    /// Apply changes in order, each in its own transaction, and answer each.
    fn push(&mut self, changes: &[Change]) -> Vec<Answer>;
    /// Every accepted change after a number, or word that the device must download the
    /// space, or that the account is gone.
    fn pull(&mut self, space_id: &str, after: u64) -> Pulled;
    /// Every row of a space as it stands.
    fn snapshot(&mut self, space_id: &str) -> Pulled;
    /// The digest of each entity's rows when the space stands at a number, and nothing
    /// when it has moved on.
    fn digests(&mut self, space_id: &str, number: u64) -> Option<Vec<EntityDigest>>;

    /// Let the time tombstones are kept run out for a space. A case arranges this.
    fn expire_tombstones(&mut self, space_id: &str);
    /// Refuse writes from clients older than a version. A case arranges this.
    fn require_client(&mut self, minimum: &str);
    /// Erase the account that owns a space. A case arranges this.
    fn erase(&mut self, space_id: &str);
}

/// A row as the service holds it: a version and contents it cannot read.
#[derive(Clone)]
struct Held {
    version: u32,
    number: u64,
    operation: String,
    key_id: Option<String>,
    payload: Option<String>,
}

type RowKey = (String, String);

#[derive(Default)]
struct Space {
    number: u64,
    rows: BTreeMap<RowKey, Held>,
    tombstones: BTreeSet<RowKey>,
    /// The number up to which tombstones are no longer kept.
    forgotten: u64,
    log: Vec<AcceptedChange>,
    accepted: BTreeMap<String, Answer>,
    consumed: BTreeSet<String>,
    erased: bool,
}

/// A stand-in for the service that keeps everything in memory.
#[derive(Default)]
pub struct Memory {
    spaces: BTreeMap<String, Space>,
    minimum_client: Vec<u32>,
}

/// A dotted version as numbers, so that 1.10 comes after 1.9.
fn dotted(version: &str) -> Vec<u32> {
    let part = |part: &str| part.parse().unwrap_or(0);
    version.split('.').map(part).collect()
}

fn answer(change: &Change, kind: AnswerKind) -> Answer {
    Answer {
        change_id: change.change_id.clone(),
        kind,
        number: None,
        version: None,
        key_id: None,
        payload: None,
        code: None,
    }
}

impl Space {
    fn refused(change: &Change, code: Code) -> Answer {
        Answer {
            code: Some(code.as_str().to_owned()),
            ..answer(change, AnswerKind::Refused)
        }
    }

    /// Check one change against the versions the space holds and apply it. The contents
    /// are never read.
    fn apply(&mut self, change: &Change) -> Answer {
        if let Some(first) = self.accepted.get(&change.change_id) {
            return first.clone();
        }
        let key = (change.entity.clone(), change.row_id.clone());
        if change
            .consumes
            .iter()
            .any(|lot| self.consumed.contains(lot))
        {
            return Self::refused(change, Code::SyncLotConsumed);
        }
        let held = self.rows.get(&key);
        let version = match (change.base_version, held) {
            _ if self.tombstones.contains(&key) => return answer(change, AnswerKind::Gone),
            (None, Some(_)) => return Self::refused(change, Code::SyncRowExists),
            (None, None) => 1,
            (Some(0), None) if change.operation == CREATE => 1,
            (Some(_), None) => return answer(change, AnswerKind::Gone),
            (Some(base), Some(held)) if held.version != base => {
                return Answer {
                    number: Some(held.number),
                    version: Some(held.version),
                    key_id: held.key_id.clone(),
                    payload: held.payload.clone(),
                    ..answer(change, AnswerKind::Stale)
                };
            }
            (Some(base), Some(_)) => base + 1,
        };
        self.number += 1;
        let held = Held {
            version,
            number: self.number,
            operation: change.operation.clone(),
            key_id: change.key_id.clone(),
            payload: change.payload.clone(),
        };
        self.log.push(Self::accepted(&key, &held));
        if change.operation == DELETE {
            self.rows.remove(&key);
            self.tombstones.insert(key);
        } else {
            self.rows.insert(key, held);
        }
        self.consumed.extend(change.consumes.iter().cloned());
        let accepted = Answer {
            number: Some(self.number),
            version: Some(version),
            ..answer(change, AnswerKind::Accepted)
        };
        self.accepted
            .insert(change.change_id.clone(), accepted.clone());
        accepted
    }

    fn accepted(key: &RowKey, held: &Held) -> AcceptedChange {
        AcceptedChange {
            number: held.number,
            entity: key.0.clone(),
            row_id: key.1.clone(),
            version: held.version,
            operation: held.operation.clone(),
            key_id: held.key_id.clone(),
            payload: held.payload.clone(),
            protocol_version: PROTOCOL,
        }
    }

    fn pulled(&self, kind: PullKind, changes: Vec<AcceptedChange>) -> Pulled {
        Pulled {
            kind,
            number: self.number,
            changes,
        }
    }
}

impl Memory {
    fn space(&mut self, space_id: &str) -> &mut Space {
        self.spaces.entry(space_id.to_owned()).or_default()
    }

    /// Everything the stand-in holds, as JSON, for a test that looks for what it must not
    /// be able to read.
    pub fn held(&self) -> Vec<String> {
        let spaces = self.spaces.values();
        let held = spaces.flat_map(|space| space.log.iter().map(to_json));
        held.collect()
    }
}

impl Service for Memory {
    fn push(&mut self, changes: &[Change]) -> Vec<Answer> {
        let minimum = self.minimum_client.clone();
        let one = |change: &Change| {
            let space = self.space(&change.space_id);
            if space.erased {
                answer(change, AnswerKind::Erased)
            } else if dotted(&change.client_version) < minimum {
                answer(change, AnswerKind::UpdateRequired)
            } else {
                space.apply(change)
            }
        };
        changes.iter().map(one).collect()
    }

    fn pull(&mut self, space_id: &str, after: u64) -> Pulled {
        let space = self.space(space_id);
        if space.erased {
            return space.pulled(PullKind::Erased, Vec::new());
        }
        if after < space.forgotten {
            return space.pulled(PullKind::Resync, Vec::new());
        }
        let later = space.log.iter().filter(|change| change.number > after);
        space.pulled(PullKind::Changes, later.cloned().collect())
    }

    fn snapshot(&mut self, space_id: &str) -> Pulled {
        let space = self.space(space_id);
        if space.erased {
            return space.pulled(PullKind::Erased, Vec::new());
        }
        let mut rows: Vec<AcceptedChange> = space
            .rows
            .iter()
            .map(|(key, held)| Space::accepted(key, held))
            .collect();
        rows.sort_by_key(|row| row.number);
        space.pulled(PullKind::Snapshot, rows)
    }

    fn digests(&mut self, space_id: &str, number: u64) -> Option<Vec<EntityDigest>> {
        let space = self.space(space_id);
        if space.erased || space.number != number {
            return None;
        }
        let rows: Vec<(&RowKey, &Held)> = space.rows.iter().collect();
        let entities = rows.chunk_by(|one, other| one.0.0 == other.0.0);
        let one = |rows: &[(&RowKey, &Held)]| {
            let versions = rows
                .iter()
                .map(|(key, held)| (key.1.as_str(), held.version));
            digest(&rows[0].0.0, versions)
        };
        Some(entities.map(one).collect())
    }

    fn expire_tombstones(&mut self, space_id: &str) {
        let space = self.space(space_id);
        space.forgotten = space.number;
        space.tombstones.clear();
        space.log.retain(|change| change.operation != DELETE);
    }

    fn require_client(&mut self, minimum: &str) {
        self.minimum_client = dotted(minimum);
    }

    fn erase(&mut self, space_id: &str) {
        let space = self.space(space_id);
        *space = Space {
            erased: true,
            ..Space::default()
        };
    }
}

/// A service with everything that passes to and from it written down, as JSON, for a test
/// that reads the traffic.
pub struct Recording<S> {
    /// The service the calls go to.
    pub service: S,
    /// Every change sent and every answer, in order, as JSON.
    pub traffic: Vec<String>,
}

impl<S: Service> Recording<S> {
    /// Record the traffic to and from a service.
    pub fn new(service: S) -> Self {
        Self {
            service,
            traffic: Vec::new(),
        }
    }

    fn record<T: serde::Serialize>(&mut self, message: T) -> T {
        self.traffic.push(to_json(&message));
        message
    }
}

impl<S: Service> Service for Recording<S> {
    fn push(&mut self, changes: &[Change]) -> Vec<Answer> {
        for change in changes {
            self.traffic.push(to_json(change));
        }
        let answers = self.service.push(changes);
        self.record(answers)
    }

    fn pull(&mut self, space_id: &str, after: u64) -> Pulled {
        let pulled = self.service.pull(space_id, after);
        self.record(pulled)
    }

    fn snapshot(&mut self, space_id: &str) -> Pulled {
        let pulled = self.service.snapshot(space_id);
        self.record(pulled)
    }

    fn digests(&mut self, space_id: &str, number: u64) -> Option<Vec<EntityDigest>> {
        let digests = self.service.digests(space_id, number);
        self.record(digests)
    }

    fn expire_tombstones(&mut self, space_id: &str) {
        self.service.expire_tombstones(space_id);
    }

    fn require_client(&mut self, minimum: &str) {
        self.service.require_client(minimum);
    }

    fn erase(&mut self, space_id: &str) {
        self.service.erase(space_id);
    }
}
