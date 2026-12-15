//! What every area of the service builds on.
//!
//! An area is one part of the service that owns its tables, its migrations, its interface to
//! the other areas, and its routes. This crate holds what they share and nothing that belongs
//! to one of them: the ids, the acting user, the traits each area implements so that export,
//! erasure, hiding, and visibility need no dependency between areas, the database as each
//! role sees it, the problem document every refusal is written as, and what every request and
//! response passes at the service's edge.

#![forbid(unsafe_code)]

pub mod actor;
pub mod areas;
pub mod contract;
pub mod db;
pub mod deprecation;
pub mod edge;
pub mod ids;
pub mod page;
pub mod problem;
pub mod request;
pub mod secret;
pub mod traits;

/// The kind of event the accounts area writes when a person takes back a consent, with the
/// consent's purpose in its payload.
pub const CONSENT_REVOKED: &str = "accounts.consent_revoked";

pub use actor::{Actor, TrustLevel, Via};
pub use db::{Database, Tx};
pub use ids::{SpaceId, UserId};
pub use problem::Problem;
pub use traits::{Moderated, Shown, UserData, Visible, Wired};

/// What an area's interface and handlers return.
pub type Result<T> = std::result::Result<T, Problem>;
