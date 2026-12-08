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
        /// The kind of row, such as `holdings` or `ledger_transactions`.
        pub entity: String,
        /// The row's id; absent when the core is to make one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub row_id: Option<String>,
        /// The operation, such as `create`, `set_fields`, or `acquire`.
        pub operation: String,
        /// The row or its changed fields, as a JSON object in text.
        pub fields: String,
    }
}

record! {
    /// What applying an operation on the device gave: the row it made or changed.
    #[derive(Default)]
    pub struct Applied {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The id of the row made or changed; absent when there is a problem.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub row_id: Option<String>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// What applying operations together on the device gave: the row each made or changed,
    /// in order, when all were applied; or, when one could not be, none applied, and the
    /// place of the first that could not be with its problem.
    #[derive(Default)]
    pub struct AppliedAll {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The id of the row each operation made or changed, in order; empty when one failed.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub row_ids: Vec<String>,
        /// The place of the first operation that could not be applied, counted from zero; absent
        /// when all were.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub failed_at: Option<u32>,
        /// What went wrong, as codes and parameters; empty when nothing did.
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
        /// A UUID made on the device, by which a retry is harmless.
        pub change_id: String,
        /// The id of the space the row is in.
        pub space_id: String,
        /// The kind of row, such as `holdings` or `ledger_transactions`.
        pub entity: String,
        /// The row's id.
        pub row_id: String,
        /// The row's version the change was made on, 0 for a `create`; absent for an appended row.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub base_version: Option<u32>,
        /// The operation, such as `create`, `set_fields`, or `acquire`.
        pub operation: String,
        /// The space key the payload is sealed under; absent when the payload is the row's JSON.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub key_id: Option<String>,
        /// The whole row as it will stand, as base64url ciphertext or JSON; absent for a `delete`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub payload: Option<String>,
        /// The ids of the lots a `split` or a `merge` uses up; empty for any other change.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub consumes: Vec<String>,
        /// The version of the sync contract the change is written in.
        pub protocol_version: u32,
        /// The version of the app that made the change.
        pub client_version: String,
        /// The version of the core that made the change.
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
        /// The id of the change answered.
        pub change_id: String,
        /// What the service said about the change.
        pub kind: AnswerKind,
        /// The change's number in the space's sequence when accepted, or the row's when stale;
        /// absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub number: Option<u64>,
        /// The row's new version when accepted, or its current one when stale; absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub version: Option<u32>,
        /// When stale, the key the row is sealed under; absent otherwise, or when it is JSON.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub key_id: Option<String>,
        /// When stale, the row as it stands, as ciphertext or as JSON; absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub payload: Option<String>,
        /// When refused, the reason's code, such as `sync.lot_consumed`; absent otherwise.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub code: Option<String>,
    }
}

record! {
    /// One accepted change, or one row of a whole download, as the service holds it.
    pub struct AcceptedChange {
        /// The change's number in the space's sequence.
        pub number: u64,
        /// The kind of row.
        pub entity: String,
        /// The row's id.
        pub row_id: String,
        /// The row's version once the change was applied.
        pub version: u32,
        /// The operation.
        pub operation: String,
        /// The space key the payload is sealed under; absent when the payload is the row's JSON.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub key_id: Option<String>,
        /// The row as it stands, as base64url ciphertext or JSON; absent when it has none.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub payload: Option<String>,
        /// The version of the sync contract the change is written in.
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
        /// What the service gave.
        pub kind: PullKind,
        /// The number in the space's sequence that the checkpoint holds up to.
        pub number: u64,
        /// The accepted changes, or every row for a snapshot, in order; empty for any other kind.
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
        /// The id of the key new writes use.
        pub current: String,
        /// Every key of the space the device holds.
        pub keys: Vec<SpaceKey>,
        /// The entities the owner has made readable to the service; empty when there are none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub readable: Vec<String>,
    }
}

record! {
    /// The changes a device has not had answered, in the order to send them.
    #[derive(Default)]
    pub struct Outgoing {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The changes to send, in order; empty when none is waiting.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub changes: Vec<Change>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

choice! {
    /// What a device should do next.
    #[derive(Default)]
    pub enum SyncState {
        /// Nothing is waiting: ask the service what the device lacks.
        #[default]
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
    #[derive(Default)]
    pub struct Progress {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// What the device should do next.
        pub state: SyncState,
        /// The number of the last checkpoint the device applied.
        pub applied: u64,
        /// How many changes are still to be answered.
        pub queued: u32,
        /// How many notices wait to be shown to the person.
        pub notices: u32,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
        /// How many things the person did are still to be answered: the changes one apply,
        /// or one apply of operations together, queued count once, and a change queued by no
        /// such call, or before the queue kept which call queued it, counts alone. It is 0
        /// only when `queued` is.
        #[serde(default)]
        #[cfg_attr(feature = "uniffi", uniffi(default))]
        pub things_waiting: u32 = 0,
    }
}

record! {
    /// The rows of one kind that both sides should hold: how many, and a digest of their ids
    /// and versions.
    pub struct EntityDigest {
        /// The kind of row.
        pub entity: String,
        /// How many rows of the kind both sides should hold.
        pub count: u32,
        /// The SHA-256 of the rows' ids and versions, in lower-case hexadecimal.
        pub digest: String,
    }
}

record! {
    /// A device's digests, and, held against the service's, whether the two agree.
    ///
    /// When they do not, `unsent` is the queue as a JSON document for the person to keep,
    /// and the device must download the space again.
    #[derive(Default)]
    pub struct Verification {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// Whether the device's digests agree with the service's; true when nothing was compared.
        pub matches: bool,
        /// The device's digest of each entity that has a row.
        pub entities: Vec<EntityDigest>,
        /// The queue as a JSON document for the person to keep; absent when the digests agree.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub unsent: Option<String>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// Something sync did that the person should see, such as a value of theirs that another
    /// device's change replaced. `detail` is a JSON object.
    pub struct Notice {
        /// The notice's number in the local database, by which it is dismissed.
        pub id: u32,
        /// What sync did, such as `field_conflict` or `gone`.
        pub kind: String,
        /// The kind of row the notice is about; empty when it is about no row.
        pub entity: String,
        /// The id of the row the notice is about; empty when it is about no row.
        pub row_id: String,
        /// What the person is shown, as a JSON object in text.
        pub detail: String,
    }
}

record! {
    /// A row of the local database. `quantity` is a lot's count, the sum of its ledger
    /// entries. `current` says, of a list's version, whether it is the one the list now
    /// stands at. `pending` says the service has not yet accepted the row as it stands.
    pub struct Record {
        /// The row's id.
        pub id: String,
        /// The row's version.
        pub version: u32,
        /// The row's contents, as a JSON object in text.
        pub record: String,
        /// A lot's count, the sum of its ledger entries; absent for a row that is not a lot.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub quantity: Option<i64>,
        /// Whether a list's version is the one the list stands at; absent for any other row.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pub current: Option<bool>,
        /// Whether the service has yet to accept the row as it stands.
        pub pending: bool,
    }
}

record! {
    /// What the local database holds: the rows asked for, and what waits to be shown.
    #[derive(Default)]
    pub struct Rows {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// The rows asked for; empty when there are none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub rows: Vec<Record>,
        /// What waits to be shown to the person; empty when nothing does.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub notices: Vec<Notice>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}

record! {
    /// What sealing a space's rows again under its current key did, and what it left.
    ///
    /// `queued` is how many rows were queued now, to be sent again under the current key.
    /// `held` names every other key that an accepted row is still sealed under, the rows
    /// just queued among them, until the service accepts them. A key it does not name seals
    /// no row on this device and can be dropped.
    #[derive(Default)]
    pub struct Resealed {
        /// The core's version, and the release the result read.
        pub stamp: Stamp,
        /// How many rows were queued now, to be sent again under the current key.
        pub queued: u32,
        /// The ids of other keys an accepted row is still sealed under; empty when there are none.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub held: Vec<String>,
        /// What went wrong, as codes and parameters; empty when nothing did.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pub problems: Vec<Problem>,
    }
}
