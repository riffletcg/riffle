//! What the service's tests share.
//!
//! Tests run against a real Postgres. Each test binary gets a database of its own, named
//! `riffle_service_<name>_test`, made afresh with the service's roles. When no Postgres
//! answers, [`database`] says so and returns nothing, and the test passes without running,
//! unless `RIFFLE_SERVICE_REQUIRE_POSTGRES` is `1`, as in continuous integration, where a
//! missing Postgres fails the test.

#![forbid(unsafe_code)]

pub mod release;

use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, OnceLock};

use riffle_service_kernel::db::{self, Credentials, Settings};
use sqlx::postgres::PgConnectOptions;
use sqlx::{AssertSqlSafe, ConnectOptions, Connection, PgConnection};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// The password of every role in a test database. It protects nothing: the databases hold
/// only what tests make up.
pub const PASSWORD: &str = "riffle-service-test";

/// The functions each library crate installs for the areas' migrations to call.
pub const INSTALLS: &[&str] = &[
    riffle_service_outbox::INSTALL,
    riffle_service_idempotency::INSTALL,
    riffle_service_limits::INSTALL,
    riffle_service_releases::INSTALL,
    riffle_service_changes::INSTALL,
    riffle_service_consented::INSTALL,
];

/// Wait for a turn at the database, and hold it until the returned value is dropped. Four
/// tests use the database at once, so their connections stay within its limit.
pub async fn slot() -> OwnedSemaphorePermit {
    static SLOTS: OnceLock<Arc<Semaphore>> = OnceLock::new();
    SLOTS
        .get_or_init(|| Arc::new(Semaphore::new(4)))
        .clone()
        .acquire_owned()
        .await
        .expect("the semaphore is never closed")
}

/// The superuser connection tests make databases with: the repository's local Postgres
/// unless `RIFFLE_SERVICE_TEST_POSTGRES` names another.
pub fn admin_url() -> String {
    std::env::var("RIFFLE_SERVICE_TEST_POSTGRES")
        .unwrap_or_else(|_| "postgres://tcg@localhost:5432/postgres".to_owned())
}

/// A scratch database.
#[derive(Clone, Debug)]
pub struct TestDatabase {
    /// How the service connects to it.
    pub settings: Settings,
    admin: PgConnectOptions,
}

impl TestDatabase {
    /// A superuser connection to the scratch database, for a test to set a scene or to look
    /// at what was stored.
    pub async fn admin(&self) -> PgConnection {
        self.admin
            .connect()
            .await
            .expect("the scratch database accepts its maker")
    }
}

/// Make the scratch database `riffle_service_<name>_test` with the roles and schemas of the
/// given areas, replacing one left by an earlier run. Returns nothing, after saying why,
/// when no Postgres answers, and panics instead when `RIFFLE_SERVICE_REQUIRE_POSTGRES` is
/// `1`.
pub async fn database(name: &str, areas: &[&str]) -> Option<TestDatabase> {
    let url = admin_url();
    let maintenance = PgConnectOptions::from_str(&url).expect("the test Postgres address is a URL");
    let mut connection = match maintenance.connect().await {
        Ok(connection) => connection,
        Err(error) if std::env::var("RIFFLE_SERVICE_REQUIRE_POSTGRES").as_deref() == Ok("1") => {
            panic!(
                "no Postgres answers at {url} ({error}), and RIFFLE_SERVICE_REQUIRE_POSTGRES is 1"
            )
        }
        Err(error) => {
            eprintln!("skipped: no Postgres answers at {url} ({error})");
            return None;
        }
    };

    let database = format!("riffle_service_{name}_test");
    execute(
        &mut connection,
        format!("DROP DATABASE IF EXISTS {database} WITH (FORCE)"),
    )
    .await;
    execute(&mut connection, format!("CREATE DATABASE {database}")).await;

    // Roles belong to the whole server, so two test binaries starting together would both
    // try to make them. One waits for the other.
    execute(&mut connection, "SELECT pg_advisory_lock(7411)".to_owned()).await;
    let admin = maintenance.clone().database(&database);
    let mut scratch = admin
        .connect()
        .await
        .expect("the new database accepts its maker");
    db::bootstrap(&mut scratch, areas, INSTALLS)
        .await
        .expect("the roles and schemas are made");
    for role in db::roles(areas) {
        execute(
            &mut scratch,
            format!("ALTER ROLE {role} PASSWORD '{PASSWORD}'"),
        )
        .await;
    }
    scratch.close().await.ok();
    execute(
        &mut connection,
        "SELECT pg_advisory_unlock(7411)".to_owned(),
    )
    .await;
    connection.close().await.ok();

    let settings = Settings {
        host: maintenance.get_host().to_owned(),
        port: maintenance.get_port(),
        name: database,
        credentials: Credentials::Shared(PASSWORD.to_owned()),
        connections: 2,
    };
    Some(TestDatabase { settings, admin })
}

async fn execute(connection: &mut PgConnection, sql: String) {
    sqlx::query(AssertSqlSafe(sql.clone()))
        .execute(connection)
        .await
        .unwrap_or_else(|error| panic!("{sql}: {error}"));
}

/// The folder that holds the service, found from this crate's own place in it.
pub fn service_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(2)
        .expect("the testing crate sits two folders inside the service")
        .to_owned()
}
