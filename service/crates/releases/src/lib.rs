//! Loading data releases into the areas that serve them.
//!
//! A release is read from an object store as it was published: `index.json` names each
//! version's manifest, and the manifest names every Parquet file with its size, its row
//! count, and its digest. Every file is checked against all three before a row of it is
//! kept. The rows go into partitions of their own, which nothing reads until the pointer
//! moves; then the release before the previous one is dropped. An area that serves releases
//! calls `kernel.install_releases()` in its migrations and names the tables of each dataset
//! it loads.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::time::Duration;

use bytes::Bytes;
use object_store::path::Path;
use object_store::{ObjectStore, ObjectStoreExt};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use riffle_service_kernel::{Database, Problem, Result, db, secret};
use serde::Deserialize;
use serde_json::Value;
use sqlx::{AssertSqlSafe, PgConnection, PgPool};

/// The SQL that defines `kernel.install_releases()`, which an area's migration calls.
pub const INSTALL: &str = include_str!("../sql/install.sql");

/// The channel the service serves to everyone.
pub const CHANNEL: &str = "latest";

/// How many rows go to the database in one statement.
const BATCH: usize = 2000;
/// How long a statement that needs a lock waits for it, and how many times it tries.
const LOCK_TIMEOUT: &str = "2s";
const LOCK_ATTEMPTS: u32 = 10;

/// A table a dataset is loaded into, which has the published table's name.
pub struct Table {
    pub name: &'static str,
    /// Whether the whole published row is also kept, as JSON, in a column `fields`: for a
    /// table whose columns are many and read together, such as the fields a search asks about.
    pub whole: bool,
}

impl Table {
    /// A table of the published table's columns alone.
    pub const fn plain(name: &'static str) -> Self {
        Self { name, whole: false }
    }
}

/// A dataset an area serves: its name in the releases and the tables it is loaded into.
pub struct Dataset {
    pub name: &'static str,
    /// The area whose schema holds the tables.
    pub area: &'static str,
    pub tables: &'static [Table],
}

#[derive(Deserialize)]
struct Index {
    current: BTreeMap<String, BTreeMap<String, String>>,
    datasets: BTreeMap<String, Vec<Version>>,
}

#[derive(Deserialize)]
struct Version {
    version: String,
    manifest_url: String,
    /// When the version was withdrawn, if it was.
    withdrawn: Option<String>,
}

#[derive(Deserialize)]
struct TableFile {
    table: String,
    path: String,
    bytes: u64,
    sha256: String,
    rows: u64,
}

/// What a load did.
#[derive(Debug, PartialEq)]
pub struct Loaded {
    pub dataset: String,
    pub release: String,
    /// Rows loaded, by table.
    pub rows: BTreeMap<String, u64>,
    /// The releases that were dropped to make room.
    pub dropped: Vec<String>,
}

fn unusable(what: &str, cause: impl std::fmt::Display) -> Problem {
    Problem::internal(format!("the release cannot be loaded: {what}: {cause}"))
}

async fn read(store: &dyn ObjectStore, path: &str) -> Result<Bytes> {
    let found = store
        .get(&Path::from(path))
        .await
        .map_err(|error| unusable(path, error))?;
    found.bytes().await.map_err(|error| unusable(path, error))
}

/// The folder a file is in, as a path the other files of a release are named under.
fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// The value a path gives for a key, where a table is laid out as `key=value` folders.
fn partition_value<'a>(path: &'a str, key: &str) -> Option<&'a str> {
    path.split('/')
        .find_map(|segment| segment.strip_prefix(key)?.strip_prefix('='))
}

/// The release of a dataset a channel serves, or nothing before the first load. The pool is
/// the role of the area that holds the dataset.
pub async fn current(pool: &PgPool, dataset: &str) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar("SELECT release FROM current WHERE dataset = $1 AND channel = $2")
            .bind(dataset)
            .bind(CHANNEL)
            .fetch_optional(pool)
            .await?,
    )
}

/// The release of a dataset the area serves, or a refusal saying none is loaded yet, under
/// the code `<area>.no_release`.
pub async fn served(pool: &PgPool, dataset: &Dataset) -> Result<String> {
    current(pool, dataset.name).await?.ok_or_else(|| {
        Problem::unavailable(
            &format!("{}.no_release", dataset.area),
            "No release is loaded yet.",
        )
        .with("dataset", dataset.name)
    })
}

/// Load a version of a dataset from a store of releases and serve it. With no version named,
/// the one the index calls the latest is loaded. The database is the release load's.
pub async fn load(
    database: &Database,
    dataset: &Dataset,
    store: &dyn ObjectStore,
    version: Option<&str>,
) -> Result<Loaded> {
    let name = dataset.name;
    let index: Index = serde_json::from_slice(&read(store, "index.json").await?)
        .map_err(|error| unusable("index.json", error))?;
    let version = match version {
        Some(version) => version,
        None => index
            .current
            .get(name)
            .and_then(|channels| channels.get(CHANNEL))
            .ok_or_else(|| unusable("index.json", format!("it names no latest {name}")))?,
    };
    let listed = index
        .datasets
        .get(name)
        .and_then(|versions| versions.iter().find(|listed| listed.version == version))
        .filter(|listed| listed.withdrawn.is_none())
        .ok_or_else(|| {
            unusable(
                version,
                format!("the index does not list it for {name}, or lists it as withdrawn"),
            )
        })?;

    let manifest_bytes = read(store, &listed.manifest_url).await?;
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .map_err(|error| unusable(&listed.manifest_url, error))?;
    let files: Vec<TableFile> = serde_json::from_value(manifest["tables"].clone())
        .map_err(|error| unusable("the manifest's tables", error))?;
    let root = folder(&listed.manifest_url);

    let mut connection = database.pool().acquire().await?;
    with_lock(
        &mut connection,
        dataset,
        "SELECT open_release($1, $2)",
        version,
    )
    .await?;

    let mut tx = database.begin().await?;
    db::enter(&mut tx, dataset.area).await?;
    sqlx::query(
        "INSERT INTO releases (dataset, release, created, manifest) \
         VALUES ($1, $2, ($3->>'created')::timestamptz, $3)",
    )
    .bind(name)
    .bind(version)
    .bind(&manifest)
    .execute(&mut *tx)
    .await?;
    let mut rows = BTreeMap::new();
    for file in files {
        if let Some(table) = dataset.tables.iter().find(|table| table.name == file.table) {
            let path = if root.is_empty() {
                file.path.clone()
            } else {
                format!("{root}/{}", file.path)
            };
            let bytes = read(store, &path).await?;
            if bytes.len() as u64 != file.bytes || secret::digest_of(&bytes) != file.sha256 {
                return Err(unusable(&path, "its size or digest is not the manifest's"));
            }
            let loaded = load_file(&mut tx, version, table, &path, bytes).await?;
            if loaded != file.rows {
                return Err(unusable(&path, "its row count is not the manifest's"));
            }
            *rows.entry(table.name.to_owned()).or_default() += loaded;
        }
    }
    tx.commit().await?;

    // The swap: from this statement on, every reader sees the new release.
    with_lock(
        &mut connection,
        dataset,
        "INSERT INTO current (dataset, channel, release) VALUES ($1, 'latest', $2) \
         ON CONFLICT (dataset, channel) DO UPDATE SET release = EXCLUDED.release, since = now()",
        version,
    )
    .await?;

    // The release before this one stays, so going back is one statement.
    let mut tx = database.begin().await?;
    db::enter(&mut tx, dataset.area).await?;
    let stale: Vec<String> = sqlx::query_scalar(
        "SELECT release FROM releases WHERE dataset = $1 AND release <> $2 \
         ORDER BY loaded_at DESC OFFSET 1",
    )
    .bind(name)
    .bind(version)
    .fetch_all(&mut *tx)
    .await?;
    tx.commit().await?;
    for release in &stale {
        with_lock(
            &mut connection,
            dataset,
            "SELECT close_release($1, $2)",
            release,
        )
        .await?;
    }
    tracing::info!(target: "riffle::releases", dataset = name, release = version, "a release was loaded");
    Ok(Loaded {
        dataset: name.to_owned(),
        release: version.to_owned(),
        rows,
        dropped: stale,
    })
}

/// Run one statement, given the dataset and a release, that takes a lock readers also take,
/// waiting only briefly for it and trying again, so a load never queues behind a long read
/// with every request behind it.
async fn with_lock(
    connection: &mut PgConnection,
    dataset: &Dataset,
    statement: &'static str,
    release: &str,
) -> Result<()> {
    let mut attempt = 1;
    loop {
        let mut tx = sqlx::Connection::begin(&mut *connection).await?;
        db::enter(&mut tx, dataset.area).await?;
        sqlx::query(AssertSqlSafe(format!(
            "SET LOCAL lock_timeout = '{LOCK_TIMEOUT}'"
        )))
        .execute(&mut *tx)
        .await?;
        let done = sqlx::query(statement)
            .bind(dataset.name)
            .bind(release)
            .execute(&mut *tx)
            .await;
        match done {
            Ok(_) => return Ok(tx.commit().await?),
            Err(sqlx::Error::Database(error))
                if error.code().as_deref() == Some("55P03") && attempt < LOCK_ATTEMPTS =>
            {
                drop(tx);
                tokio::time::sleep(Duration::from_millis(200 * u64::from(attempt))).await;
                attempt += 1;
            }
            Err(error) => return Err(error.into()),
        }
    }
}

/// Load one Parquet file's rows into a table. The rows travel as JSON, written from Arrow
/// as the published types say, and the database turns them into the table's own columns:
/// a column the table does not have is left out, and a decimal stays exact.
async fn load_file(
    tx: &mut PgConnection,
    release: &str,
    table: &Table,
    path: &str,
    bytes: Bytes,
) -> Result<u64> {
    let batches = ParquetRecordBatchReaderBuilder::try_new(bytes)
        .map_err(|error| unusable(path, error))?
        .with_batch_size(BATCH)
        .build()
        .map_err(|error| unusable(path, error))?;
    let whole = if table.whole {
        " || jsonb_build_object('fields', r)"
    } else {
        ""
    };
    let name = table.name;
    let statement = format!(
        "INSERT INTO {name} SELECT * FROM jsonb_populate_recordset(NULL::{name}, \
           (SELECT jsonb_agg(r || jsonb_build_object('release', $2::text, \
                    'game_id', coalesce(r->>'game_id', $3)){whole}) \
            FROM jsonb_array_elements($1::text::jsonb) AS r))"
    );
    let game = partition_value(path, "game_id");
    let mut loaded = 0;
    for batch in batches {
        let batch = batch.map_err(|error| unusable(path, error))?;
        let mut writer = arrow_json::ArrayWriter::new(Vec::new());
        writer
            .write(&batch)
            .and_then(|()| writer.finish())
            .map_err(|error| unusable(path, error))?;
        let rows = String::from_utf8(writer.into_inner()).map_err(|error| unusable(path, error))?;
        if batch.num_rows() > 0 {
            sqlx::query(AssertSqlSafe(statement.clone()))
                .bind(rows)
                .bind(release)
                .bind(game)
                .execute(&mut *tx)
                .await?;
        }
        loaded += batch.num_rows() as u64;
    }
    Ok(loaded)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_files_game_is_read_from_its_folder() {
        let path = "catalog/2026.12.0/tables/items/game_id=mtg/part-0.parquet";
        assert_eq!(partition_value(path, "game_id"), Some("mtg"));
        assert_eq!(
            partition_value("tables/games/part-0.parquet", "game_id"),
            None
        );
        assert_eq!(
            folder("catalog/2026.12.0/manifest.json"),
            "catalog/2026.12.0"
        );
        assert_eq!(folder("manifest.json"), "");
    }
}
