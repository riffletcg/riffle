//! The device half of sync.
//!
//! A signed-in device keeps the person's rows in a local database and works against it,
//! online or not. Everything a person does is applied there first and queued as a change: a
//! named operation on one row. In a round with the service the device sends its queue, takes
//! an answer for each change, and applies what other devices did, a whole checkpoint at a
//! time. The service orders changes and checks versions. It cannot read a private row, so
//! it never merges: where two devices changed one row, this crate does, on the device.
//!
//! The crate owns no network and no clock. A host carries the changes to the service and
//! the answers back, and gives the path of the database, which the `store` crate owns. The
//! contract between the two halves is written out in `core/contracts/sync/`.
//!
//! # A round
//!
//! 1. [`outgoing`] gives the changes to send. Each stays in the queue, marked as on its way.
//! 2. [`settle`] takes the service's answers.
//! 3. [`checkpoint`] applies what the service holds since the last checkpoint. It refuses
//!    while a change is on its way and unanswered.
//! 4. [`verify`] holds the device's digests against the service's.
//!
//! [`status`] says what comes next at any time.
//!
//! # Rotating a space's key
//!
//! New writes use the keyring's current key. [`reseal`] queues the rows still sealed under
//! an older key to be sent again under the current one, and names the older keys rows are
//! still under; a key it no longer names can be dropped.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod device;
mod fields;
pub mod kinds;

#[cfg(feature = "cases")]
pub mod cases;
#[cfg(feature = "cases")]
pub mod standin;

use riffle_core_api::{
    Answer, Applied, AppliedAll, Code, EntityDigest, Keyring, Operation, Outgoing, Problem,
    Progress, Pulled, Resealed, Rows, Stamp, Verification,
};
use riffle_core_store::{Result, Store};

use device::{Device, SPACE, notices, problem, standing};

pub use device::digest;
pub use fields::{Fields, merge};

/// The version of the contract between a device and the service that this core speaks.
pub const PROTOCOL: u32 = 1;

/// A result that says only that something went wrong.
pub trait Failed {
    /// The result of a step that gave this problem and nothing else.
    fn failed(problem: Problem) -> Self;
}

/// Each result says it failed by its problem alone, with every other field at its default.
macro_rules! failed {
    ( $( $result:ty ),* ) => {
        $(
            impl Failed for $result {
                fn failed(problem: Problem) -> Self {
                    Self {
                        problems: vec![problem],
                        ..Self::default()
                    }
                }
            }
        )*
    };
}

failed!(
    Applied,
    AppliedAll,
    Outgoing,
    Progress,
    Resealed,
    Rows,
    Verification
);

/// Progress on a database that holds nothing: one that could not be read, or one that is gone.
fn nothing_held(problems: Vec<Problem>) -> Progress {
    Progress {
        problems,
        ..Progress::default()
    }
}

/// Open the database at a path, making it when there is none, and do one step against
/// it. Only the step that binds a new database, [`begin`], is done this way. A database
/// that cannot be opened is the step's problem.
pub fn with<T: Failed>(database: &str, step: impl FnOnce(&mut Store) -> T) -> T {
    opened(Store::open(database), step)
}

/// Open the database at a path that holds one already and do one step against it. A path
/// that holds no database is the step's problem, and nothing is made there.
pub fn with_existing<T: Failed>(database: &str, step: impl FnOnce(&mut Store) -> T) -> T {
    opened(Store::open_existing(database), step)
}

fn opened<T: Failed>(store: Result<Store>, step: impl FnOnce(&mut Store) -> T) -> T {
    match store {
        Ok(mut store) => step(&mut store),
        Err(problem) => T::failed(problem),
    }
}

/// Do a step's work in one transaction, and say how it went in the step's own result.
fn step<T, R: Failed>(
    store: &mut Store,
    work: impl FnOnce(&Device) -> Result<T>,
    done: impl FnOnce(T) -> R,
) -> R {
    stepped(store, false, work, done)
}

/// Do a step that is one thing the person did, as `step` does, with every change it queues
/// naming it.
fn act<T, R: Failed>(
    store: &mut Store,
    work: impl FnOnce(&Device) -> Result<T>,
    done: impl FnOnce(T) -> R,
) -> R {
    stepped(store, true, work, done)
}

fn stepped<T, R: Failed>(
    store: &mut Store,
    acting: bool,
    work: impl FnOnce(&Device) -> Result<T>,
    done: impl FnOnce(T) -> R,
) -> R {
    let worked = store.transaction(|tables| {
        let device = if acting {
            Device::acting(tables)?
        } else {
            Device::open(tables)?
        };
        work(&device)
    });
    match worked {
        Ok(worked) => done(worked),
        Err(problem) => R::failed(problem),
    }
}

/// Queue the rows still sealed under an older key of the space to be sent again under the
/// keyring's current key, and name the older keys rows are still sealed under.
pub fn reseal(store: &mut Store, keyring: &Keyring) -> Resealed {
    let resealed = |(queued, held)| Resealed {
        stamp: Stamp::default(),
        queued,
        held,
        problems: Vec::new(),
    };
    act(store, |device| device.reseal(keyring), resealed)
}

/// Where the device stands, with the problem of the step that led here when it had one.
fn progress(store: &mut Store, worked: Result<()>) -> Progress {
    match store.transaction(standing) {
        Ok(standing) => Progress {
            stamp: Stamp::new(None),
            state: standing.state,
            applied: standing.applied,
            queued: standing.queued,
            things_waiting: standing.things_waiting,
            notices: standing.notices,
            problems: worked.err().into_iter().collect(),
        },
        Err(problem) => Progress::failed(problem),
    }
}

/// Bind a database to the space it caches. A new database takes the space; one that holds
/// another space is refused.
pub fn begin(store: &mut Store, space_id: &str) -> Progress {
    let begun = store.transaction(|tables| match tables.meta(SPACE)? {
        None => tables.set_meta(SPACE, space_id),
        Some(held) if held == space_id => Ok(()),
        Some(held) => Err(problem(Code::StoreWrongSpace, &[("space_id", held.into())])),
    });
    progress(store, begun)
}

/// Where the device stands and what it should do next.
pub fn status(store: &mut Store) -> Progress {
    progress(store, Ok(()))
}

/// Apply something a person did to the local rows, and queue it for the service.
pub fn apply(store: &mut Store, operation: &Operation) -> Applied {
    let applied = |row_id| Applied {
        stamp: Stamp::new(None),
        row_id: Some(row_id),
        problems: Vec::new(),
    };
    act(store, |device| device.apply(operation), applied)
}

/// Apply operations together, as one transaction: every one is applied and queued, or, when
/// one cannot be, none is.
pub fn apply_all(store: &mut Store, operations: &[Operation]) -> AppliedAll {
    let mut failed_at = None;
    let applied = store.transaction(|tables| {
        let device = Device::acting(tables)?;
        let mut row_ids = Vec::new();
        for (place, operation) in operations.iter().enumerate() {
            failed_at = u32::try_from(place).ok();
            row_ids.push(device.apply(operation)?);
        }
        failed_at = None;
        Ok(row_ids)
    });
    match applied {
        Ok(row_ids) => AppliedAll {
            stamp: Stamp::new(None),
            row_ids,
            failed_at: None,
            problems: Vec::new(),
        },
        Err(problem) => AppliedAll {
            failed_at,
            ..AppliedAll::failed(problem)
        },
    }
}

/// The changes to send to the service now, at most `limit` of them.
pub fn outgoing(
    store: &mut Store,
    keyring: &Keyring,
    client_version: &str,
    limit: u32,
) -> Outgoing {
    let outgoing = |changes| Outgoing {
        stamp: Stamp::new(None),
        changes,
        problems: Vec::new(),
    };
    step(
        store,
        |device| device.outgoing(keyring, client_version, limit),
        outgoing,
    )
}

/// Take the service's answers to the changes that were sent.
pub fn settle(store: &mut Store, keyring: &Keyring, answers: &[Answer]) -> Progress {
    let settled = store.transaction(|tables| Device::open(tables)?.settle(keyring, answers));
    progress(store, settled)
}

/// Apply what the service holds up to a number, as one transaction.
pub fn checkpoint(store: &mut Store, keyring: &Keyring, pulled: &Pulled) -> Progress {
    let applied = store.transaction(|tables| Device::open(tables)?.checkpoint(keyring, pulled));
    progress(store, applied)
}

fn verification(
    matches: bool,
    entities: Vec<EntityDigest>,
    unsent: Option<String>,
) -> Verification {
    Verification {
        stamp: Stamp::new(None),
        matches,
        entities,
        unsent,
        problems: Vec::new(),
    }
}

/// The device's digests, for a host to send or to show.
pub fn digests(store: &mut Store) -> Verification {
    let digests = |entities| verification(true, entities, None);
    step(store, |device| device.digests(), digests)
}

/// Hold the device's digests against the service's for the same checkpoint.
pub fn verify(store: &mut Store, theirs: &[EntityDigest]) -> Verification {
    let verified =
        |(entities, unsent): (_, Option<String>)| verification(unsent.is_none(), entities, unsent);
    step(store, |device| device.verify(theirs), verified)
}

fn listed(rows: Vec<riffle_core_api::Record>, notices: Vec<riffle_core_api::Notice>) -> Rows {
    Rows {
        stamp: Stamp::new(None),
        rows,
        notices,
        problems: Vec::new(),
    }
}

/// The rows of an entity as the device shows them, with what waits to be shown about them.
pub fn rows(store: &mut Store, entity: &str) -> Rows {
    let about = |notice: &riffle_core_api::Notice| notice.entity == entity;
    let read = store.transaction(|tables| {
        let rows = Device::open(tables)?.rows(entity)?;
        Ok((rows, notices(tables)?))
    });
    match read {
        Ok((rows, notices)) => listed(rows, notices.into_iter().filter(about).collect()),
        Err(problem) => Rows::failed(problem),
    }
}

/// Everything sync did that waits to be shown to the person.
pub fn waiting_notices(store: &mut Store) -> Rows {
    match store.transaction(notices) {
        Ok(notices) => listed(Vec::new(), notices),
        Err(problem) => Rows::failed(problem),
    }
}

/// Forget a notice the person has seen.
pub fn dismiss(store: &mut Store, notice: u32) -> Progress {
    let dismissed = store.transaction(|tables| tables.dismiss(notice));
    progress(store, dismissed)
}

/// Keep the browser's local databases where they outlast the page. See
/// [`riffle_core_store::keep_in_browser`].
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub async fn keep_in_browser() -> Progress {
    nothing_held(
        riffle_core_store::keep_in_browser()
            .await
            .err()
            .into_iter()
            .collect(),
    )
}

/// Remove the database at a path and everything in it, as signing out does. The device's
/// keys are the host's to remove.
pub fn sign_out(database: &str) -> Progress {
    nothing_held(Store::destroy(database).err().into_iter().collect())
}
