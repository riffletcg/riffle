//! What crosses for the device's local database and its half of sync.
//!
//! A row's contents cross as the text of a JSON object, because a row has as many shapes as
//! there are kinds of data and every host already reads JSON.

use crate::{Problem, SpaceKey, Stamp};

record! {
    /// Something a person did to one row, to be applied on the device first and sent later.
    ///
    /// `fields` is a JSON object: the whole row for `create` and for an appended row, and the
    /// fields that changed for `set_fields` and `move`, where a field given as null is
    /// removed. With no `row_id` the core makes one.
    ///
    /// A ledger transaction's `entries` say what it adds to and takes from each lot, as
    /// objects with a `holding_id` and a `qty`. Its `holdings`, when given, are the lots it
    /// opens, each a whole row with its `id`; they are created once the transaction is
    /// accepted and are not kept in the transaction's own row.
    pub struct Operation {
        pub entity: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub row_id: Option<String>,
        pub operation: String,
        pub fields: String,
    }
}

record! {
    /// What applying an operation on the device gave: the row it made or changed.
    pub struct Applied {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub row_id: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// What applying operations together on the device gave: the row each made or changed,
    /// in order, when all were applied; or, when one could not be, none applied, and the
    /// place of the first that could not be with its problem.
    pub struct AppliedAll {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub row_ids: Vec<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub failed_at: Option<u32>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// A change as the device sends it: a named operation on one row.
    ///
    /// `change_id` is made on the device and is also the key that makes a retry harmless.
    /// `base_version` is the version of the row the change was made on; an appended row has
    /// none. With a `key_id` the payload is ciphertext; without one it is the row's JSON,
    /// for data its owner has made readable. `consumes` names the lots a split or a merge
    /// uses up, so that the service can refuse a second change that uses one of them.
    pub struct Change {
        pub change_id: String,
        pub space_id: String,
        pub entity: String,
        pub row_id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub base_version: Option<u32>,
        pub operation: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub key_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub payload: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub consumes: Vec<String>,
        pub protocol_version: u32,
        pub client_version: String,
        pub core_version: String,
    }
}

choice! {
    /// What the service said about one change.
    pub enum AnswerKind {
        /// Applied, with its number in the space's sequence and the row's new version.
        Accepted,
        /// The row has moved on: the answer carries its current version and contents.
        Stale,
        /// The row has been deleted.
        Gone,
        /// Refused for a reason the answer's code names.
        Refused,
        /// The client is older than the service accepts writes from.
        UpdateRequired,
        /// The account has been erased.
        Erased,
    }
}

record! {
    /// The service's answer to one change.
    pub struct Answer {
        pub change_id: String,
        pub kind: AnswerKind,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub number: Option<u64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub version: Option<u32>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub key_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub payload: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub code: Option<String>,
    }
}

record! {
    /// One accepted change, or one row of a whole download, as the service holds it.
    pub struct AcceptedChange {
        pub number: u64,
        pub entity: String,
        pub row_id: String,
        pub version: u32,
        pub operation: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub key_id: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub payload: Option<String>,
        pub protocol_version: u32,
    }
}

choice! {
    /// What the service gave a device that asked what it lacks.
    pub enum PullKind {
        /// Every accepted change after the number the device named.
        Changes,
        /// Every row of the space, for a new device or one that must start again.
        Snapshot,
        /// The device has been away too long to catch up and must download the space.
        Resync,
        /// The account has been erased.
        Erased,
    }
}

record! {
    /// A checkpoint: what the service holds up to `number`.
    pub struct Pulled {
        pub kind: PullKind,
        pub number: u64,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub changes: Vec<AcceptedChange>,
    }
}

record! {
    /// The space keys a device holds: every key by its id, and the one new writes use.
    ///
    /// `readable` names the entities whose rows the owner has made readable to the service;
    /// they are sent as they are, and every other row is sent as ciphertext.
    pub struct Keyring {
        pub current: String,
        pub keys: Vec<SpaceKey>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub readable: Vec<String>,
    }
}

record! {
    /// The changes a device has not had answered, in the order to send them.
    pub struct Outgoing {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub changes: Vec<Change>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

choice! {
    /// What a device should do next.
    pub enum SyncState {
        /// Nothing is waiting: ask the service what the device lacks.
        Idle,
        /// Changes are waiting to be sent or answered.
        Send,
        /// The device must download the space again.
        Download,
        /// The service refuses writes from this client until it is updated.
        UpdateRequired,
        /// The account is gone and so is the local database: remove the device's keys.
        Erased,
    }
}

record! {
    /// Where a device stands after a step of sync.
    ///
    /// `applied` is the number of the last checkpoint, `queued` the changes still to be
    /// answered, and `notices` how many things wait to be shown to the person.
    pub struct Progress {
        pub stamp: Stamp,
        pub state: SyncState,
        pub applied: u64,
        pub queued: u32,
        pub notices: u32,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// The rows of one kind that both sides should hold: how many, and a digest of their ids
    /// and versions.
    pub struct EntityDigest {
        pub entity: String,
        pub count: u32,
        pub digest: String,
    }
}

record! {
    /// A device's digests, and, held against the service's, whether the two agree.
    ///
    /// When they do not, `unsent` is the queue as a JSON document for the person to keep,
    /// and the device must download the space again.
    pub struct Verification {
        pub stamp: Stamp,
        pub matches: bool,
        pub entities: Vec<EntityDigest>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub unsent: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// Something sync did that the person should see, such as a value of theirs that another
    /// device's change replaced. `detail` is a JSON object.
    pub struct Notice {
        pub id: u32,
        pub kind: String,
        pub entity: String,
        pub row_id: String,
        pub detail: String,
    }
}

record! {
    /// A row of the local database. `quantity` is a lot's count, the sum of its ledger
    /// entries. `current` says, of a list's version, whether it is the one the list now
    /// stands at. `pending` says the service has not yet accepted the row as it stands.
    pub struct Record {
        pub id: String,
        pub version: u32,
        pub record: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub quantity: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub current: Option<bool>,
        pub pending: bool,
    }
}

record! {
    /// What the local database holds: the rows asked for, and what waits to be shown.
    pub struct Rows {
        pub stamp: Stamp,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub rows: Vec<Record>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub notices: Vec<Notice>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}
