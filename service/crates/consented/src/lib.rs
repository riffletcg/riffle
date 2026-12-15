//! What the consented feed shares.
//!
//! A person who turns on sharing with Riffle's database, for one kind of data at a time,
//! lets the service pass those rows to the platform's builds, without their name: each
//! contributor is known by a pseudonym made with a secret only the service holds, so the
//! platform can count contributors and never tell who they are. Each area that holds such
//! rows keeps its own feed, written in the transaction that writes the row, and serves it
//! under its own prefix to the platform's read-only token. A cell the builds make of these
//! rows is published only when it meets the minimum-count rule, and the rule lives in one
//! place: the `[cells]` table of `curation/quality.toml`, which the platform reads too.
//!
//! A person who turns a switch off, or erases their account, takes back what they shared:
//! their rows of that kind, or all of them, are deleted from the feed. What the platform
//! already published stays, since a published cell counts enough people that no one of them
//! can be told from it.
//!
//! A row is served only once every transaction that could still write before it has ended,
//! so the reader never passes over a row committed late. The cost is that one long
//! transaction anywhere on the database, once it has written, holds back every row written
//! after it began until it ends. The service keeps its own transactions short; a long
//! migration, or a session left open by hand after a write, delays the feed for as long as
//! it runs.

#![forbid(unsafe_code)]

use std::sync::{Arc, OnceLock};

use async_trait::async_trait;
use axum::http::{HeaderMap, header};
use hmac::{Hmac, KeyInit, Mac};
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::secret::{self, hex};
use riffle_service_kernel::{CONSENT_REVOKED, Database, Problem, Result, UserId};
use riffle_service_outbox::Event;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::Sha256;
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::ToSchema;

/// The SQL that defines `kernel.install_consented()`, which an area's migration calls.
pub const INSTALL: &str = include_str!("../sql/install.sql");

/// The consent a person gives to share one kind of data, as `share_with_riffle:<kind>`.
pub const SHARE_WITH_RIFFLE: &str = "share_with_riffle";

/// The kinds of data a person may share, each turned on by a switch of its own.
pub const SWITCHES: &[&str] = &["lists", "collection", "match_results", "opened_packs"];

/// The prefix of the token the platform reads the feed with.
pub const READER: &str = "rff";

/// A kind of row in the feed: the switch that shares it, and the version of its schema in
/// `service/contracts/consented/`.
pub struct Kind {
    pub name: &'static str,
    pub switch: &'static str,
    pub schema_version: &'static str,
}

impl Kind {
    /// The consent that shares rows of this kind.
    pub fn purpose(&self) -> String {
        format!("{SHARE_WITH_RIFFLE}:{}", self.switch)
    }
}

/// A saved version of a list, as its lines.
pub const LIST: Kind = Kind {
    name: "list",
    switch: "lists",
    schema_version: "1.0.0",
};

/// The result a player recorded at a table.
pub const MATCH_RESULT: Kind = Kind {
    name: "match_result",
    switch: "match_results",
    schema_version: "1.0.0",
};

/// Every kind of row the feed carries.
pub const KINDS: &[&Kind] = &[&LIST, &MATCH_RESULT];

/// Whether a consent names a kind of data to share.
pub fn is_purpose(purpose: &str) -> bool {
    switch_of(purpose).is_some()
}

/// The switch a consent turns on, when it names a kind of data to share.
fn switch_of(purpose: &str) -> Option<&str> {
    purpose
        .strip_prefix(SHARE_WITH_RIFFLE)
        .and_then(|rest| rest.strip_prefix(':'))
        .filter(|switch| SWITCHES.contains(switch))
}

/// The version of the words a person agreed to for a purpose, while they have not taken it
/// back. The accounts area answers it.
#[async_trait]
pub trait Agreed: Send + Sync {
    async fn text_version(&self, user: UserId, purpose: &str) -> Result<Option<String>>;
}

/// The feed as an area holds it: the secret pseudonyms are made with, the digest of the
/// platform's token, and who answers what a person agreed to.
#[derive(Clone)]
pub struct Feed {
    secret: Arc<[u8]>,
    reader: Arc<str>,
    agreed: Arc<dyn Agreed>,
}

/// One row of the feed.
#[derive(Debug, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct Shared {
    pub kind: String,
    /// The version of the kind's schema the fields follow.
    pub schema_version: String,
    /// The version of the words the contributor agreed to.
    pub text_version: String,
    /// The contributor's pseudonym, the same for one person throughout the feed.
    pub contributor: String,
    #[schema(value_type = Object)]
    pub fields: Value,
    #[serde(with = "time::serde::rfc3339")]
    pub shared_at: OffsetDateTime,
}

/// A row of the feed with where it stands in the feed's order: the transaction that wrote
/// it, and its number.
#[derive(sqlx::FromRow)]
struct Written {
    written_by: String,
    number: i64,
    #[sqlx(flatten)]
    shared: Shared,
}

impl Feed {
    /// A feed whose pseudonyms are made with `secret` and which only the holder of the token
    /// whose digest is `reader` may read.
    pub fn new(secret: &[u8], reader: &str, agreed: Arc<dyn Agreed>) -> Self {
        Self {
            secret: secret.into(),
            reader: reader.into(),
            agreed,
        }
    }

    /// Put a row in the area's feed, in the transaction that writes what it shares, when
    /// its owner shares rows of its kind.
    pub async fn share(
        &self,
        tx: &mut PgConnection,
        kind: &Kind,
        user: UserId,
        fields: &Value,
    ) -> Result<()> {
        let Some(text_version) = self.agreed.text_version(user, &kind.purpose()).await? else {
            return Ok(());
        };
        sqlx::query(
            "INSERT INTO consented_rows (kind, schema_version, text_version, contributor, fields) \
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(kind.name)
        .bind(kind.schema_version)
        .bind(text_version)
        .bind(pseudonym(&self.secret, user))
        .bind(fields)
        .execute(tx)
        .await?;
        Ok(())
    }

    /// Delete every row a contributor shared in the area whose schema the erasure is in.
    pub async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        sqlx::query("DELETE FROM consented_rows WHERE contributor = $1")
            .bind(pseudonym(&self.secret, user))
            .execute(erasure)
            .await?;
        Ok(())
    }

    /// A page of the area's feed, for the platform's token alone.
    async fn read(
        &self,
        db: &Database,
        headers: &HeaderMap,
        page: &PageRequest,
    ) -> Result<Page<Shared>> {
        let presented = headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "))
            .filter(|token| token.starts_with(READER));
        if presented.map(secret::digest).as_deref() != Some(&*self.reader) {
            return Err(Problem::unauthenticated());
        }
        let (transaction, number) = page.after::<(String, i64)>()?.unwrap_or_default();
        let mut tx = db.begin().await?;
        let rows: Vec<Written> = sqlx::query_as(
            "SELECT written_by::text, number, kind, schema_version, text_version, contributor, \
                        fields, shared_at \
                 FROM consented_rows \
                 WHERE written_by < pg_snapshot_xmin(pg_current_snapshot()) \
                   AND (written_by, number) > ($1::xid8, $2) \
                 ORDER BY written_by, number LIMIT $3",
        )
        .bind(if transaction.is_empty() {
            "0"
        } else {
            &transaction
        })
        .bind(number)
        .bind(page.size() + 1)
        .fetch_all(&mut *tx)
        .await?;
        let rows: Vec<((String, i64), Shared)> = rows
            .into_iter()
            .map(|row| ((row.written_by, row.number), row.shared))
            .collect();
        let page = Page::new(rows, page.size(), |(position, _)| position.clone());
        Ok(Page {
            items: page.items.into_iter().map(|(_, shared)| shared).collect(),
            next_page_token: page.next_page_token,
        })
    }
}

/// Delete a contributor's rows of the kinds a switch shares, from an area's feed, when an
/// event says they turned that switch off. An area that keeps a feed hands it every event.
pub async fn withdraw(feed: Option<&Feed>, db: &Database, event: &Event) -> Result<()> {
    let switch = event.payload["purpose"].as_str().and_then(switch_of);
    if let (Some(feed), true, Some(switch), Some(user)) = (
        feed,
        event.is("accounts", CONSENT_REVOKED),
        switch,
        event.user_id,
    ) {
        let kinds: Vec<&str> = KINDS
            .iter()
            .filter(|kind| kind.switch == switch)
            .map(|kind| kind.name)
            .collect();
        sqlx::query("DELETE FROM consented_rows WHERE kind = ANY($1) AND contributor = $2")
            .bind(&kinds)
            .bind(pseudonym(&feed.secret, UserId(user)))
            .execute(db.pool())
            .await?;
    }
    Ok(())
}

/// A page of an area's feed, or the answer that this copy keeps none.
pub async fn serve(
    feed: Option<&Feed>,
    db: &Database,
    headers: &HeaderMap,
    page: &PageRequest,
) -> Result<Page<Shared>> {
    let feed = feed.ok_or_else(|| {
        Problem::unavailable(
            "consented.feed_off",
            "This copy of the service keeps no consented feed.",
        )
    })?;
    feed.read(db, headers, page).await
}

/// The limits on a published cell of consented rows, as `curation/quality.toml` sets them.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct Cells {
    /// The fewest people whose rows a cell may hold.
    pub min_contributors: u32,
    /// The largest share of a cell one person's rows may be.
    pub max_share: f64,
}

#[derive(Deserialize)]
struct Quality {
    cells: Cells,
}

/// The limits on a published cell, read once from the file the platform reads.
pub fn cells() -> Cells {
    static CELLS: OnceLock<Cells> = OnceLock::new();
    *CELLS.get_or_init(|| {
        let quality: Quality = toml::from_str(include_str!("../../../../curation/quality.toml"))
            .expect("curation/quality.toml has a [cells] table");
        quality.cells
    })
}

impl Cells {
    /// Whether a cell of consented rows may be published: enough contributors, none holding
    /// too large a share, and, where it was published before, a change in contributors of
    /// none or of enough of them, so no one person's rows can be told from the difference.
    pub fn publishable(&self, contributors: u32, top_share: f64, before: Option<u32>) -> bool {
        let grown = before.map_or(0, |before| contributors.abs_diff(before));
        contributors >= self.min_contributors
            && top_share <= self.max_share
            && !(0 < grown && grown < self.min_contributors)
    }
}

/// The pseudonym a contributor is known by in the feed: the same for one person every
/// time, and of no use to anyone without the service's secret.
pub fn pseudonym(secret: &[u8], user: UserId) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret).expect("a key of any length");
    mac.update(user.0.as_bytes());
    hex(&mac.finalize().into_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limits_are_the_ones_the_platform_reads() {
        assert_eq!(
            cells(),
            Cells {
                min_contributors: 10,
                max_share: 0.5
            }
        );
    }

    #[test]
    fn a_cell_needs_enough_contributors_none_too_large_and_no_small_change() {
        let cells = cells();
        assert!(cells.publishable(10, 0.5, None));
        assert!(!cells.publishable(9, 0.1, None), "too few people");
        assert!(
            !cells.publishable(20, 0.51, None),
            "one person is most of it"
        );
        assert!(
            !cells.publishable(11, 0.2, Some(10)),
            "one person's rows told by the difference"
        );
        assert!(
            cells.publishable(20, 0.2, Some(10)),
            "ten more people hide any one"
        );
        assert!(
            cells.publishable(12, 0.2, Some(12)),
            "an unchanged set of people"
        );
    }

    #[test]
    fn a_purpose_shares_one_kind_of_data() {
        assert!(is_purpose("share_with_riffle:lists"));
        assert_eq!(MATCH_RESULT.purpose(), "share_with_riffle:match_results");
        for purpose in [
            "share_with_riffle",
            "share_with_riffle:",
            "share_with_riffle:email",
        ] {
            assert!(!is_purpose(purpose), "{purpose}");
        }
    }

    #[test]
    fn a_pseudonym_is_steady_for_one_person_and_differs_by_person_and_secret() {
        let (one, other) = (UserId::new(), UserId::new());
        assert_eq!(pseudonym(b"secret", one), pseudonym(b"secret", one));
        assert_ne!(pseudonym(b"secret", one), pseudonym(b"secret", other));
        assert_ne!(pseudonym(b"secret", one), pseudonym(b"another", one));
        assert_eq!(pseudonym(b"secret", one).len(), 64);
    }
}
