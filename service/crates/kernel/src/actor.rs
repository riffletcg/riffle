//! Who a request acts for.

use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime};
use uuid::Uuid;

use crate::{SpaceId, UserId};

/// How far an account is trusted with text other people see. A new account starts at the
/// lowest level and earns the next by its age and a clean history.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, utoipa::ToSchema,
)]
#[serde(transparent)]
pub struct TrustLevel(pub i16);

impl TrustLevel {
    pub const NEW: Self = Self(0);
}

/// What a request proved itself with.
#[derive(Clone, Debug, PartialEq)]
pub enum Via {
    /// A session, begun by a passkey or an emailed link.
    Session { session_id: Uuid, passkey: bool },
    /// A token the user made for their own tools, with the scopes it carries.
    Token { token_id: Uuid, scopes: Vec<String> },
}

/// The signed-in user a request acts for.
#[derive(Clone, Debug, PartialEq)]
pub struct Actor {
    pub user: UserId,
    pub space: SpaceId,
    pub trust: TrustLevel,
    /// Whether the account is staff. Staff rights also need a passkey: see [`Actor::is_staff`].
    pub staff: bool,
    pub via: Via,
    /// When the user last proved who they are.
    pub authenticated_at: OffsetDateTime,
}

impl Actor {
    /// Whether the request may do what a scope names, such as `social:write`. A session may
    /// do everything its user may; a token only what it was made for.
    pub fn allows(&self, scope: &str) -> bool {
        match &self.via {
            Via::Session { .. } => true,
            Via::Token { scopes, .. } => scopes.iter().any(|held| held == scope),
        }
    }

    /// Whether the user proved who they are within the window, in a session.
    pub fn authenticated_within(&self, window: Duration) -> bool {
        matches!(self.via, Via::Session { .. })
            && OffsetDateTime::now_utc() - self.authenticated_at <= window
    }

    /// Whether the request has staff rights: a staff account, signed in with a passkey.
    pub fn is_staff(&self) -> bool {
        self.staff && matches!(self.via, Via::Session { passkey: true, .. })
    }
}
