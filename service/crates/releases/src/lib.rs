//! Loading data releases into the areas that serve them.
//!
//! A release is read from a bucket as it was published, and checked before a row of it is
//! kept:
//!
//! - the bucket's `index.json`: its signature, that this reader knows its major version,
//!   that its serial is no lower than that of an index a release was loaded from before,
//!   that it has not expired, and that it lists the version on the dataset's channel,
//!   unwithdrawn, with the digest of the manifest read;
//! - the manifest: its signature, that this reader knows its major version, and that it is
//!   the dataset, version, and channel asked for;
//! - `SHA256SUMS`: its signature, and that it gives each table file the manifest's digest;
//! - every table file: its size, digest, and row count, against the manifest.
//!
//! Each signature is a Sigstore bundle beside its file, by [`signing::SIGNER`]. The rows go
//! into partitions of their own, which nothing reads until the pointer moves; then the
//! release before the previous one is dropped. An area that serves releases calls
//! `kernel.install_releases()` in its migrations and names the tables of each dataset it
//! loads.
//!
//! An area sends what it reads from a release with [`released`], or [`moderated`] where
//! moderation shapes it, so the answer names the release and a cache keeps it no longer
//! than the release is served.

#![forbid(unsafe_code)]

mod answers;
pub mod signing;

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use object_store::path::Path;
use object_store::{ObjectStore, ObjectStoreExt};
use parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder;
use riffle_service_kernel::{Database, Problem, Result, db, secret};
use serde::Deserialize;
use serde_json::{Map, Value};
use sqlx::{AssertSqlSafe, PgConnection, PgPool};
use time::OffsetDateTime;

use crate::signing::{BUNDLE, SIGNER, Verifier};

pub use answers::{RELEASE_HEADER, moderated, not_modified, released};

/// The SQL that defines `kernel.install_releases()`, which an area's migration calls.
pub const INSTALL: &str = include_str!("../sql/install.sql");

/// The public channel of every build, which the service serves to everyone.
pub const LATEST: &str = "latest";

/// The private channel, read only by the service, whose datasets may name a person.
pub const PRIVATE: &str = "private";

/// The index's and the manifest's major versions this reader knows.
const INDEX_MAJOR: &str = "1";
const MANIFEST_MAJOR: &str = "2";

/// How many rows go to the database in one statement.
const BATCH: usize = 2000;
/// How long a statement that needs a lock waits for it, and how many times it tries.
const LOCK_TIMEOUT: &str = "2s";
const LOCK_ATTEMPTS: u32 = 10;

/// A table a dataset is loaded into, which has the published table's name.
pub struct Table {
    /// The published table's name, which is also the table's.
    pub name: &'static str,
    /// For a table whose columns are many and read together, such as the fields a search
    /// asks about, the whole published row is also kept, as JSON, in a column `fields`, once
    /// it passes this check. The database checks a plain table's columns by their types, but
    /// not what JSON holds, so whatever reads the JSON says what it can read.
    pub whole: Option<Check>,
}

/// A check of one published row that is kept whole: nothing, or the field that cannot be
/// read and why. A release with one such row is not loaded.
pub type Check = fn(&Map<String, Value>) -> std::result::Result<(), String>;

impl Table {
    /// A table of the published table's columns alone.
    pub const fn plain(name: &'static str) -> Self {
        Self { name, whole: None }
    }

    /// A table of the published table's columns and its whole rows, each checked first.
    pub const fn whole(name: &'static str, check: Check) -> Self {
        Self {
            name,
            whole: Some(check),
        }
    }
}

/// A dataset an area serves: its name in the releases, the channel it is read from, and
/// the tables it is loaded into.
pub struct Dataset {
    /// The dataset's name in the index and its manifests, such as `catalog`.
    pub name: &'static str,
    /// The channel it is read from: [`LATEST`], or [`PRIVATE`].
    pub channel: &'static str,
    /// The area whose schema holds the tables.
    pub area: &'static str,
    /// The tables loaded; a published table not named here is not read.
    pub tables: &'static [Table],
}

/// A bucket of releases, and what checks the signatures of what it holds.
#[derive(Clone)]
pub struct Bucket {
    /// Where the bucket is, such as `s3://releases`, which names it in the record of the
    /// newest index loaded from it.
    pub address: String,
    pub store: Arc<dyn ObjectStore>,
    pub verifier: Arc<dyn Verifier>,
}

#[derive(Deserialize)]
struct Index {
    index_version: String,
    /// Raised by one at every signing, so an older index has a lower one.
    serial: i64,
    #[serde(with = "time::serde::rfc3339")]
    expires: OffsetDateTime,
    current: BTreeMap<String, BTreeMap<String, String>>,
    datasets: BTreeMap<String, Vec<Version>>,
}

#[derive(Deserialize)]
struct Version {
    version: String,
    channel: String,
    manifest_url: String,
    manifest_sha256: String,
    /// When the version was withdrawn, if it was.
    withdrawn: Option<String>,
}

#[derive(Deserialize)]
struct Manifest {
    manifest_version: String,
    dataset: String,
    version: String,
    channel: String,
    tables: Vec<TableFile>,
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
    /// The dataset loaded.
    pub dataset: String,
    /// The version loaded, which is now served.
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

/// A file and its signature, checked: its bytes, once its bundle signs them.
async fn signed(bucket: &Bucket, path: &str) -> Result<Bytes> {
    let data = read(&*bucket.store, path).await?;
    let bundle = read(&*bucket.store, &format!("{path}{BUNDLE}")).await?;
    bucket
        .verifier
        .verify(&data, &bundle, &SIGNER)
        .await
        .map_err(|cause| unusable(path, format!("its signature does not hold: {cause}")))?;
    Ok(data)
}

/// Whether a version, such as `2.0.0`, has the major version given.
fn major_is(version: &str, major: &str) -> bool {
    version.split('.').next() == Some(major)
}

/// Each path a `SHA256SUMS` file names, with its digest.
fn sums(path: &str, text: &[u8]) -> Result<BTreeMap<String, String>> {
    let text = std::str::from_utf8(text).map_err(|error| unusable(path, error))?;
    text.lines()
        .map(|line| match line.split_once("  ") {
            Some((digest, named)) if digest.len() == 64 && !named.is_empty() => {
                Ok((named.to_owned(), digest.to_owned()))
            }
            _ => Err(unusable(
                path,
                format!("a line is not a digest and a path: {line:?}"),
            )),
        })
        .collect()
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

/// The release of a dataset being served, or nothing before the first load. The pool is the
/// role of the area that holds the dataset.
pub async fn current(pool: &PgPool, dataset: &Dataset) -> Result<Option<String>> {
    Ok(
        sqlx::query_scalar("SELECT release FROM current WHERE dataset = $1 AND channel = $2")
            .bind(dataset.name)
            .bind(dataset.channel)
            .fetch_optional(pool)
            .await?,
    )
}

/// The release of a dataset the area serves, or a refusal saying none is loaded yet, under
/// the code `<area>.no_release`.
pub async fn served(pool: &PgPool, dataset: &Dataset) -> Result<String> {
    current(pool, dataset).await?.ok_or_else(|| {
        Problem::unavailable(
            &format!("{}.no_release", dataset.area),
            "No release is loaded yet.",
        )
        .with("dataset", dataset.name)
    })
}

/// Load a version of a dataset from a bucket of releases and serve it. With no version
/// named, the one the index calls the newest on the dataset's channel is loaded. The
/// database is the release load's.
pub async fn load(
    database: &Database,
    dataset: &Dataset,
    bucket: &Bucket,
    version: Option<&str>,
) -> Result<Loaded> {
    let (name, channel) = (dataset.name, dataset.channel);
    let index: Index = serde_json::from_slice(&signed(bucket, "index.json").await?)
        .map_err(|error| unusable("index.json", error))?;
    if !major_is(&index.index_version, INDEX_MAJOR) {
        return Err(unusable(
            "index.json",
            "it is of an index version this service does not read",
        ));
    }
    refuse_rollback(database, &bucket.address, index.serial).await?;
    if index.expires <= OffsetDateTime::now_utc() {
        return Err(unusable("index.json", "it has expired, so it may be stale"));
    }
    let version = match version {
        Some(version) => version,
        None => index
            .current
            .get(name)
            .and_then(|channels| channels.get(channel))
            .ok_or_else(|| unusable("index.json", format!("it names no {channel} {name}")))?,
    };
    let listed = index
        .datasets
        .get(name)
        .and_then(|versions| {
            versions
                .iter()
                .find(|listed| listed.version == version && listed.channel == channel)
        })
        .filter(|listed| listed.withdrawn.is_none())
        .ok_or_else(|| {
            unusable(
                version,
                format!(
                    "the index does not list it for {name} on {channel}, or lists it as withdrawn"
                ),
            )
        })?;

    let manifest_bytes = signed(bucket, &listed.manifest_url).await?;
    if secret::digest_of(&manifest_bytes) != listed.manifest_sha256 {
        return Err(unusable(
            &listed.manifest_url,
            "its digest is not the index's",
        ));
    }
    let manifest: Value = serde_json::from_slice(&manifest_bytes)
        .map_err(|error| unusable(&listed.manifest_url, error))?;
    let read_manifest =
        Manifest::deserialize(&manifest).map_err(|error| unusable(&listed.manifest_url, error))?;
    if !major_is(&read_manifest.manifest_version, MANIFEST_MAJOR)
        || (
            read_manifest.dataset.as_str(),
            read_manifest.version.as_str(),
            read_manifest.channel.as_str(),
        ) != (name, version, channel)
    {
        return Err(unusable(
            &listed.manifest_url,
            format!("it is not a manifest this service reads of {name} {version} on {channel}"),
        ));
    }
    let files = read_manifest.tables;
    let root = folder(&listed.manifest_url);
    let within = |path: &str| {
        if root.is_empty() {
            path.to_owned()
        } else {
            format!("{root}/{path}")
        }
    };
    let sums_path = within("SHA256SUMS");
    let summed = sums(&sums_path, &signed(bucket, &sums_path).await?)?;
    if let Some(file) = files
        .iter()
        .find(|file| summed.get(&file.path) != Some(&file.sha256))
    {
        return Err(unusable(
            &within(&file.path),
            "SHA256SUMS does not give it the manifest's digest",
        ));
    }

    let mut connection = database.pool().acquire().await?;
    with_lock(
        &mut connection,
        dataset.area,
        "SELECT open_release($1, $2)",
        &[name, version],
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
            let path = within(&file.path);
            let bytes = read(&*bucket.store, &path).await?;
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
        dataset.area,
        "INSERT INTO current (dataset, channel, release) VALUES ($1, $2, $3) \
         ON CONFLICT (dataset, channel) DO UPDATE SET release = EXCLUDED.release, since = now()",
        &[name, channel, version],
    )
    .await?;
    // The index is trusted now: none older is loaded from this bucket again.
    sqlx::query(
        "INSERT INTO kernel.release_indexes (bucket, serial) VALUES ($1, $2) \
         ON CONFLICT (bucket) DO UPDATE \
         SET serial = greatest(release_indexes.serial, EXCLUDED.serial), loaded_at = now()",
    )
    .bind(&bucket.address)
    .bind(index.serial)
    .execute(database.pool())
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
            dataset.area,
            "SELECT close_release($1, $2)",
            &[name, release],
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

/// Refuse an index whose serial is lower than that of an index a release was already loaded
/// from in the same bucket: it is older than what the service has trusted, perhaps replayed
/// to serve a release since withdrawn, as TUF's rule against rollback describes.
async fn refuse_rollback(database: &Database, bucket: &str, serial: i64) -> Result<()> {
    let newest: Option<i64> =
        sqlx::query_scalar("SELECT serial FROM kernel.release_indexes WHERE bucket = $1")
            .bind(bucket)
            .fetch_optional(database.pool())
            .await?;
    match newest {
        Some(newest) if serial < newest => {
            tracing::error!(
                target: "riffle::releases",
                bucket,
                serial,
                newest,
                "an index older than one already loaded was refused"
            );
            Err(Problem::conflict(
                "releases.index_rolled_back",
                "The bucket's index is older than one a release was already loaded from.",
            )
            .with("serial", serial)
            .with("newest", newest))
        }
        _ => Ok(()),
    }
}

/// Run one statement in an area's schema, with the values given, that takes a lock readers
/// also take, waiting only briefly for it and trying again, so a load never queues behind a
/// long read with every request behind it.
async fn with_lock(
    connection: &mut PgConnection,
    area: &str,
    statement: &'static str,
    values: &[&str],
) -> Result<()> {
    let mut attempt = 1;
    loop {
        let mut tx = sqlx::Connection::begin(&mut *connection).await?;
        db::enter(&mut tx, area).await?;
        sqlx::query(AssertSqlSafe(format!(
            "SET LOCAL lock_timeout = '{LOCK_TIMEOUT}'"
        )))
        .execute(&mut *tx)
        .await?;
        let done = values
            .iter()
            .fold(sqlx::query(statement), |query, value| query.bind(*value))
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
/// a column the table does not have is left out, and a decimal stays exact. A row kept
/// whole is checked first, and the first that fails stops the load.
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
    let whole = if table.whole.is_some() {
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
            if let Some(check) = table.whole {
                let written: Vec<Map<String, Value>> =
                    serde_json::from_str(&rows).map_err(|error| unusable(path, error))?;
                for (at, row) in written.iter().enumerate() {
                    check(row).map_err(|cause| {
                        unusable(path, format!("row {}: {cause}", loaded + at as u64 + 1))
                    })?;
                }
            }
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
