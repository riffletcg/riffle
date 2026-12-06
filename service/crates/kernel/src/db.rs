//! The database as each role sees it.
//!
//! Every area has a schema of its own name, a migration role that owns its tables and never
//! serves a request, and a runtime role that reads only that schema. A few workers have roles
//! of their own, each with policies as narrow as its job, and one role, used only by the
//! scheduled dump, may read past row-level security. A superuser runs [`bootstrap`] once to
//! make them; nothing in the running service connects as one.

use std::path::PathBuf;
use std::time::Duration;

use sqlx::migrate::{MigrateError, Migrator};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::{AssertSqlSafe, ConnectOptions, PgConnection, PgPool, Postgres};
use uuid::Uuid;

use crate::{Actor, SpaceId, UserId};

/// A transaction on one role's connection.
pub type Tx = sqlx::Transaction<'static, Postgres>;

/// Delivers every area's outbox.
pub const RELAY: &str = "riffle_relay";
/// Loads releases into the catalog's tables.
pub const RELEASE_LOAD: &str = "riffle_release_load";
/// Erases one account's rows in every area.
pub const ERASURE: &str = "riffle_erasure";
/// Reads reports and the review queue for the staff screens.
pub const STAFF: &str = "riffle_staff";
/// Reads everything for the scheduled dump. It is the only role that passes row-level
/// security, and the service never connects as it.
pub const DUMP: &str = "riffle_dump";

const WORKERS: &[&str] = &[RELAY, RELEASE_LOAD, ERASURE, STAFF];

/// The role that serves an area's requests.
pub fn runtime_role(area: &str) -> String {
    format!("riffle_{area}")
}

/// The role that owns an area's tables and runs its migrations.
pub fn migration_role(area: &str) -> String {
    format!("riffle_{area}_migrate")
}

/// Every role the service's database has for the given areas.
pub fn roles(areas: &[&str]) -> Vec<String> {
    let per_area = areas
        .iter()
        .flat_map(|area| [runtime_role(area), migration_role(area)]);
    let fixed = WORKERS.iter().chain([&DUMP]).map(|role| (*role).to_owned());
    per_area.chain(fixed).collect()
}

/// Where each role's password is read from.
#[derive(Clone, Debug)]
pub enum Credentials {
    /// A directory with one file per role, named for the role, holding its password.
    Directory(PathBuf),
    /// One password for every role, for a database made for a test.
    Shared(String),
}

/// Where the database is.
#[derive(Clone, Debug)]
pub struct Settings {
    pub host: String,
    pub port: u16,
    pub name: String,
    pub credentials: Credentials,
    /// The most connections any one role holds open.
    pub connections: u32,
}

impl Settings {
    /// How to connect as a role.
    pub fn options(&self, role: &str) -> std::io::Result<PgConnectOptions> {
        let password = match &self.credentials {
            Credentials::Directory(directory) => std::fs::read_to_string(directory.join(role))?
                .trim()
                .to_owned(),
            Credentials::Shared(password) => password.clone(),
        };
        Ok(PgConnectOptions::new_without_pgpass()
            .host(&self.host)
            .port(self.port)
            .database(&self.name)
            .username(role)
            .password(&password)
            .application_name("riffle-service"))
    }

    /// The same settings as an address, for a tool that takes one.
    pub fn url(&self, role: &str) -> std::io::Result<String> {
        Ok(self.options(role)?.to_url_lossy().to_string())
    }
}

/// One role's connections to the database.
#[derive(Clone, Debug)]
pub struct Database {
    pool: PgPool,
}

impl Database {
    /// A pool of connections as a role, opened as they are first needed.
    pub fn connect(settings: &Settings, role: &str) -> std::io::Result<Self> {
        let pool = PgPoolOptions::new()
            .max_connections(settings.connections)
            .acquire_timeout(Duration::from_secs(5))
            .connect_lazy_with(settings.options(role)?);
        Ok(Self { pool })
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }

    /// A transaction that acts for nobody: it sees only rows that belong to no one, or that
    /// a policy written for the system admits.
    pub async fn begin(&self) -> sqlx::Result<Tx> {
        self.pool.begin().await
    }

    /// A transaction that acts for a user in a space. Row-level security admits their rows
    /// and no one else's, whatever the statements inside it ask for.
    pub async fn acting(&self, user: UserId, space: SpaceId) -> sqlx::Result<Tx> {
        let mut tx = self.pool.begin().await?;
        act(&mut tx, user, space).await?;
        Ok(tx)
    }

    /// A transaction that acts for the signed-in user of a request.
    pub async fn acting_as(&self, actor: &Actor) -> sqlx::Result<Tx> {
        self.acting(actor.user, actor.space).await
    }

    /// A transaction that carries out a moderation decision: it reaches shown text whoever
    /// wrote it, where a table's policy for moderation admits it, and nothing else.
    pub async fn moderating(&self) -> sqlx::Result<Tx> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SELECT set_config('riffle.moderating', 'on', true)")
            .execute(&mut *tx)
            .await?;
        Ok(tx)
    }

    /// A transaction that holds the digest of a secret the caller presented, which shows it
    /// the one row that secret belongs to.
    pub async fn presenting(&self, digest: &str) -> sqlx::Result<Tx> {
        let mut tx = self.pool.begin().await?;
        present(&mut tx, digest).await?;
        Ok(tx)
    }
}

/// Make a transaction hold the digest of a presented secret from here on.
pub async fn present(connection: &mut PgConnection, digest: &str) -> sqlx::Result<()> {
    sqlx::query("SELECT set_config('riffle.presented', $1, true)")
        .bind(digest)
        .execute(connection)
        .await?;
    Ok(())
}

/// Make a transaction admit, from here on, the rows shared with the groups given, which are
/// the groups the acting user is in.
pub async fn in_groups(connection: &mut PgConnection, groups: &[Uuid]) -> sqlx::Result<()> {
    let groups = format!(
        "{{{}}}",
        groups
            .iter()
            .map(Uuid::to_string)
            .collect::<Vec<_>>()
            .join(",")
    );
    sqlx::query("SELECT set_config('riffle.groups', $1, true)")
        .bind(groups)
        .execute(connection)
        .await?;
    Ok(())
}

/// Make a transaction act for a user in a space from here on.
pub async fn act(connection: &mut PgConnection, user: UserId, space: SpaceId) -> sqlx::Result<()> {
    sqlx::query(
        "SELECT set_config('riffle.user_id', $1, true), set_config('riffle.space_id', $2, true)",
    )
    .bind(user.to_string())
    .bind(space.to_string())
    .execute(connection)
    .await?;
    Ok(())
}

/// Delete a user's rows from tables of the current schema whose rows carry `user_id`, which
/// is most of what an area's erasure is.
pub async fn delete_owned(
    connection: &mut PgConnection,
    tables: &[&str],
    user: UserId,
) -> sqlx::Result<()> {
    for table in tables {
        sqlx::query(AssertSqlSafe(format!(
            "DELETE FROM {table} WHERE user_id = $1"
        )))
        .bind(user.0)
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}

/// Point a worker's transaction at one area's schema, so the same statements serve each.
pub async fn enter(connection: &mut PgConnection, area: &str) -> sqlx::Result<()> {
    sqlx::query("SELECT set_config('search_path', $1, true)")
        .bind(area)
        .execute(connection)
        .await?;
    Ok(())
}

/// Make the roles and schemas for the given areas, connected as a superuser.
///
/// `installs` is the SQL each library crate brings: the functions that create its table in
/// an area's schema. Passwords are not set here: whoever runs the database sets them. Running
/// it again changes nothing.
pub async fn bootstrap(
    admin: &mut PgConnection,
    areas: &[&str],
    installs: &[&str],
) -> sqlx::Result<()> {
    for role in roles(areas) {
        let attributes = if role == DUMP {
            "LOGIN BYPASSRLS"
        } else {
            "LOGIN"
        };
        execute(
            admin,
            format!(
                "DO $$ BEGIN IF NOT EXISTS (SELECT FROM pg_roles WHERE rolname = '{role}') \
                 THEN CREATE ROLE {role} {attributes}; END IF; END $$"
            ),
        )
        .await?;
    }
    execute(admin, format!("GRANT pg_read_all_data TO {DUMP}")).await?;

    // Only the service's own roles may connect to its database.
    let database: String = sqlx::query_scalar("SELECT quote_ident(current_database())")
        .fetch_one(&mut *admin)
        .await?;
    execute(
        admin,
        format!("REVOKE CONNECT ON DATABASE {database} FROM PUBLIC"),
    )
    .await?;
    for role in roles(areas) {
        execute(
            admin,
            format!("GRANT CONNECT ON DATABASE {database} TO {role}"),
        )
        .await?;
    }

    sqlx::raw_sql(include_str!("../sql/bootstrap.sql"))
        .execute(&mut *admin)
        .await?;
    for install in installs {
        sqlx::raw_sql(AssertSqlSafe(*install))
            .execute(&mut *admin)
            .await?;
    }

    for area in areas {
        let (runtime, migration) = (runtime_role(area), migration_role(area));
        execute(
            admin,
            format!("CREATE SCHEMA IF NOT EXISTS {area} AUTHORIZATION {migration}"),
        )
        .await?;
        execute(
            admin,
            format!("GRANT USAGE ON SCHEMA {area} TO {runtime}, {RELAY}, {ERASURE}"),
        )
        .await?;
        for role in [&runtime, &migration] {
            execute(
                admin,
                format!("ALTER ROLE {role} IN DATABASE {database} SET search_path = {area}"),
            )
            .await?;
        }
        // The budget of every statement and transaction that serves a request.
        for setting in [
            "statement_timeout = '5s'",
            "lock_timeout = '2s'",
            "idle_in_transaction_session_timeout = '30s'",
        ] {
            execute(
                admin,
                format!("ALTER ROLE {runtime} IN DATABASE {database} SET {setting}"),
            )
            .await?;
        }
    }
    if areas.contains(&"moderation") {
        execute(
            admin,
            format!("GRANT USAGE ON SCHEMA moderation TO {STAFF}"),
        )
        .await?;
    }
    Ok(())
}

async fn execute(connection: &mut PgConnection, sql: String) -> sqlx::Result<()> {
    sqlx::query(AssertSqlSafe(sql)).execute(connection).await?;
    Ok(())
}

/// How many times a migration waits again for a lock before giving up.
const LOCK_ATTEMPTS: u32 = 10;

/// Run an area's migrations as its migration role.
///
/// Each statement waits for a lock for a few seconds at most and the run is tried again, so a
/// migration never queues behind a long transaction with every request queued behind it.
pub async fn migrate(
    settings: &Settings,
    area: &str,
    migrator: &Migrator,
) -> Result<(), MigrateError> {
    let options = settings
        .options(&migration_role(area))
        .map_err(|error| MigrateError::Source(Box::new(error)))?;
    let mut attempt = 1;
    loop {
        let mut connection = options.connect().await?;
        sqlx::query("SET lock_timeout = '5s'")
            .execute(&mut connection)
            .await?;
        match migrator.run(&mut connection).await {
            Err(error) if is_lock_timeout(&error) && attempt < LOCK_ATTEMPTS => {
                tracing::warn!(
                    area,
                    attempt,
                    "a migration waited too long for a lock and is tried again"
                );
                tokio::time::sleep(Duration::from_millis(500 * u64::from(attempt))).await;
                attempt += 1;
            }
            result => return result,
        }
    }
}

fn is_lock_timeout(error: &MigrateError) -> bool {
    let database = match error {
        MigrateError::Execute(sqlx::Error::Database(database)) => database,
        MigrateError::ExecuteMigration(sqlx::Error::Database(database), _) => database,
        _ => return false,
    };
    database.code().as_deref() == Some("55P03")
}
