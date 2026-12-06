//! The accounts area: who a person is to the service.
//!
//! It owns sign-in by passkeys and by emailed links, sessions, the tokens a user makes for
//! their own tools, consents, the wrapped keys of a user's private data, the security and
//! access logs, and the two requests that reach every area: export and erasure. It depends
//! on no other area. Everything another area needs from it is a method of [`Accounts`].

#![forbid(unsafe_code)]

mod consents;
mod erasure;
mod events;
mod keys;
mod links;
mod passkeys;
mod profile;
mod sessions;
mod shape;
mod staff;
mod support;
mod tokens;

use std::sync::Arc;

use object_store::ObjectStore;
use riffle_service_consented::Agreed;
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::{Database, Problem, Result, TrustLevel, UserData, UserId, Wired, db};
use riffle_service_limits::{Limit, Limiter};
use riffle_service_mail::Mailer;
use riffle_service_payments::Payments;
use sqlx::migrate::Migrator;
use time::{Duration, OffsetDateTime};
use url::Url;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use webauthn_rs::{Webauthn, WebauthnBuilder};

pub use erasure::ErasureLog;
pub use sessions::{LINK_COOKIE, SESSION_COOKIE, authenticate, token_scope};
pub use support::SIGNATURE as PAYMENT_SIGNATURE;

/// What the routes take and return, for a client written in Rust and for the tests.
pub mod wire {
    pub use crate::consents::{ConsentView, Grant};
    pub use crate::erasure::{ErasureRequest, Export};
    pub use crate::events::{AccessEntry, SecurityEvent};
    pub use crate::keys::{
        AccountKeysView, DeviceApprovalRequest, DeviceApprovalView, NewSpaceKey, PasskeyWrap,
        SealedMasterKey, SpaceKeyView, StoredAccountKeys,
    };
    pub use crate::links::{LinkRequest, LinkRequested, Redeem};
    pub use crate::passkeys::{
        AuthenticationFinish, CeremonyStarted, PasskeyView, RegistrationFinish,
    };
    pub use crate::profile::{EmailChange, Me, SpaceSettings};
    pub use crate::sessions::{ClientKind, Refresh, SessionStarted, SessionView};
    pub use crate::support::Support;
    pub use crate::tokens::{CreatedToken, NewToken, TokenView};
}

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "accounts";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// What an account's rules are set to.
#[derive(Clone, Debug)]
pub struct Settings {
    /// The website's origin, which is also the only origin a passkey is used from.
    pub origin: Url,
    /// The youngest a person may be to hold an account.
    pub minimum_age: u8,
    /// How long after proving who they are a user may do what needs a fresh proof.
    pub fresh_for: Duration,
    /// How long a session lasts, whatever its use.
    pub session_lifetime: Duration,
    /// How long a session lasts without being used.
    pub session_idle: Duration,
    /// How long a device's access token works before it must be traded for a new one.
    pub access_lifetime: Duration,
    /// How long an emailed link works.
    pub link_lifetime: Duration,
    /// How long a passkey ceremony may take between its two requests.
    pub ceremony_lifetime: Duration,
    /// How long a new device's request for the master key waits for an answer.
    pub approval_lifetime: Duration,
    /// The longest a token a user makes may last.
    pub token_lifetime_most: Duration,
    /// Sign-in attempts and link requests from one address.
    pub sign_in_per_address: Limit,
    /// Links sent to one address of email.
    pub links_per_email: Limit,
}

impl Settings {
    /// The rules for a website at an origin, with every number at its default.
    pub fn at(origin: Url) -> Self {
        Self {
            origin,
            minimum_age: 13,
            fresh_for: Duration::minutes(10),
            session_lifetime: Duration::days(90),
            session_idle: Duration::days(30),
            access_lifetime: Duration::minutes(15),
            link_lifetime: Duration::minutes(15),
            ceremony_lifetime: Duration::minutes(5),
            approval_lifetime: Duration::minutes(10),
            token_lifetime_most: Duration::days(365),
            sign_in_per_address: Limit::per_minute("sign_in", 20),
            links_per_email: Limit {
                name: "links",
                requests: 5,
                window: std::time::Duration::from_secs(900),
            },
        }
    }
}

/// The accounts area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Accounts {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    erasure: Database,
    settings: Settings,
    webauthn: Webauthn,
    mailer: Arc<dyn Mailer>,
    limiter: Limiter,
    erasure_log: ErasureLog,
    user_data: Wired<dyn UserData>,
    /// What takes payments, when this copy takes any.
    payments: Option<Arc<dyn Payments>>,
}

/// What another area, or a member of staff, may know of an account.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize, utoipa::ToSchema)]
pub struct Account {
    pub user_id: UserId,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub trust_level: TrustLevel,
    pub staff: bool,
    /// Set once the account has been erased, when only this line of it is left.
    #[serde(with = "time::serde::rfc3339::option")]
    pub deleted_at: Option<OffsetDateTime>,
}

impl Accounts {
    /// The area over a database, a mail sender, the store the erasure log is kept in, and
    /// the payment provider, if this copy takes payments.
    pub fn new(
        database: &DatabaseSettings,
        settings: Settings,
        mailer: Arc<dyn Mailer>,
        erasure_log: Arc<dyn ObjectStore>,
        payments: Option<Arc<dyn Payments>>,
    ) -> std::result::Result<Self, String> {
        let connect = |role: &str| {
            Database::connect(database, role).map_err(|error| format!("{role}: {error}"))
        };
        let db = connect(&db::runtime_role(AREA))?;
        let host = settings
            .origin
            .host_str()
            .ok_or("the website's origin has no host")?;
        let webauthn = WebauthnBuilder::new(host, &settings.origin)
            .and_then(|builder| builder.rp_name("Riffle").build())
            .map_err(|error| format!("the passkey settings are not usable: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                limiter: Limiter::new(riffle_service_limits::Postgres(db.clone())),
                db,
                erasure: connect(db::ERASURE)?,
                settings,
                webauthn,
                mailer,
                erasure_log: ErasureLog::new(erasure_log),
                user_data: Wired::new(),
                payments,
            }),
        })
    }

    /// Hand the area every area's export and erasure, its own included. The binary calls
    /// this once, when every area exists.
    pub fn wire_user_data(&self, areas: &[Arc<dyn UserData>]) {
        self.inner.user_data.set(areas);
    }

    /// The area's routes, to be served under `/v1/accounts`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(links::request_link))
            .routes(routes!(links::redeem_link))
            .routes(routes!(passkeys::start_authentication))
            .routes(routes!(passkeys::finish_authentication))
            .routes(routes!(passkeys::start_registration))
            .routes(routes!(passkeys::finish_registration))
            .routes(routes!(passkeys::list_passkeys))
            .routes(routes!(passkeys::remove_passkey))
            .routes(routes!(sessions::current_session, sessions::sign_out))
            .routes(routes!(sessions::list_sessions))
            .routes(routes!(sessions::end_session))
            .routes(routes!(sessions::refresh_session))
            .routes(routes!(profile::me))
            .routes(routes!(profile::update_space))
            .routes(routes!(profile::change_email))
            .routes(routes!(tokens::list_tokens, tokens::create_token))
            .routes(routes!(tokens::revoke_token))
            .routes(routes!(consents::list_consents, consents::grant_consent))
            .routes(routes!(consents::revoke_consent))
            .routes(routes!(keys::read_keys, keys::store_keys))
            .routes(routes!(keys::store_passkey_wrap))
            .routes(routes!(keys::list_space_keys, keys::add_space_key))
            .routes(routes!(
                keys::list_device_approvals,
                keys::request_device_approval
            ))
            .routes(routes!(keys::read_device_approval))
            .routes(routes!(keys::approve_device))
            .routes(routes!(keys::refuse_device))
            .routes(routes!(events::list_security_events))
            .routes(routes!(events::list_access_log))
            .routes(routes!(erasure::export))
            .routes(routes!(erasure::erase))
            .routes(routes!(staff::read_account))
            .routes(routes!(staff::close_account))
            .routes(routes!(support::start))
            .routes(routes!(support::paid))
            .layer(axum::middleware::from_fn(sessions::sessions_only))
            .with_state(self.clone())
    }

    /// What the service knows of an account, or nothing if there is none.
    pub async fn account(&self, user: UserId) -> Result<Option<Account>> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let row = sqlx::query!(
            "SELECT created_at, trust_level, staff, deleted_at FROM users WHERE user_id = $1",
            user.0
        )
        .fetch_optional(&mut *tx)
        .await?;
        Ok(row.map(|row| Account {
            user_id: user,
            created_at: row.created_at,
            trust_level: TrustLevel(row.trust_level),
            staff: row.staff,
            deleted_at: row.deleted_at,
        }))
    }

    /// The address mail for a user goes to, unless the account is gone.
    pub async fn email(&self, user: UserId) -> Result<Option<String>> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let email = sqlx::query_scalar!(
            "SELECT email FROM users WHERE user_id = $1 AND deleted_at IS NULL",
            user.0
        )
        .fetch_optional(&mut *tx)
        .await?;
        Ok(email.flatten())
    }

    /// Record the trust level the moderation area worked out for a user.
    pub async fn set_trust_level(&self, user: UserId, level: TrustLevel) -> Result<()> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        sqlx::query!(
            "UPDATE users SET trust_level = $2 WHERE user_id = $1",
            user.0,
            level.0
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Whether a user has agreed to a purpose and not taken it back.
    pub async fn has_consent(&self, user: UserId, purpose: &str) -> Result<bool> {
        Ok(self.text_version(user, purpose).await?.is_some())
    }

    /// Record that a member of staff read or acted on something of a user's. Every staff
    /// route in every area calls this before it answers.
    pub async fn record_staff_access(
        &self,
        staff: UserId,
        subject: UserId,
        action: &str,
    ) -> Result<()> {
        self.record_access(subject, "staff", staff.0, action).await
    }

    /// Make an account staff, or stop it being staff. Only the command line calls this.
    pub async fn set_staff(&self, email: &str, staff: bool) -> Result<bool> {
        let email = shape::email(email)?;
        let mut tx = self
            .inner
            .db
            .presenting(&riffle_service_kernel::secret::digest(&email))
            .await?;
        let Some(user) = sqlx::query_scalar!("SELECT user_id FROM users WHERE email = $1", email)
            .fetch_optional(&mut *tx)
            .await?
        else {
            return Ok(false);
        };
        db::act(&mut tx, UserId(user), UserId(user).into()).await?;
        sqlx::query!(
            "UPDATE users SET staff = $2 WHERE user_id = $1",
            user,
            staff
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(true)
    }

    /// Delete what has outlived its purpose: ended ceremonies and links, lapsed sessions, and
    /// log lines more than a year old.
    pub async fn sweep(&self) -> Result<()> {
        let mut tx = self.inner.db.begin().await?;
        sqlx::query!("DELETE FROM ceremonies WHERE expires_at < now()")
            .execute(&mut *tx)
            .await?;
        sqlx::query!("DELETE FROM email_links WHERE expires_at < now()")
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            "DELETE FROM sessions WHERE expires_at < now() OR last_seen_at < now() - interval '30 days'"
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!("DELETE FROM security_events WHERE at < now() - interval '1 year'")
            .execute(&mut *tx)
            .await?;
        sqlx::query!("DELETE FROM access_log WHERE at < now() - interval '1 year'")
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        Ok(())
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        self.inner.limiter.clone()
    }

    fn fresh(&self, actor: &riffle_service_kernel::Actor) -> Result<()> {
        if actor.authenticated_within(self.inner.settings.fresh_for) {
            Ok(())
        } else {
            Err(Problem::reauthenticate())
        }
    }
}

/// The version of the words a user agreed to for a purpose, while they have not taken it back,
/// which tells the consented feed what each row was shared under.
#[async_trait::async_trait]
impl Agreed for Accounts {
    async fn text_version(&self, user: UserId, purpose: &str) -> Result<Option<String>> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        Ok(sqlx::query_scalar!(
            "SELECT text_version FROM consents WHERE user_id = $1 AND purpose = $2 AND revoked_at IS NULL",
            user.0,
            purpose
        )
        .fetch_optional(&mut *tx)
        .await?)
    }
}
