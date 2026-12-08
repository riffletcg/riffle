//! The private players dataset: who each pseudonym in the metagame's results is at its
//! source, which handles may be shown, and each source's name, games, and the address of a
//! player's profile page there.
//! It is read from the releases' private channel, and only this area reads it.

use std::collections::BTreeMap;

use riffle_service_kernel::{Result, UserId};
use riffle_service_releases::{self as releases, Bucket, Dataset, Loaded, PRIVATE, Table};
use uuid::Uuid;

use crate::handles::HandleSource;
use crate::{AREA, Accounts};

/// A player's handle that may be shown, and the user whose verified claim links it to their
/// profile, if one does.
#[derive(Clone, Debug, PartialEq)]
pub struct ShownHandle {
    /// The handle, as the source shows it.
    pub handle: String,
    /// The user whose verified claim decides for the handle.
    pub claimant: Option<UserId>,
}

/// The players dataset of the releases' private channel.
pub const PLAYERS: Dataset = Dataset {
    name: "players",
    channel: PRIVATE,
    area: AREA,
    tables: &[Table::plain("players"), Table::plain("player_sources")],
};

impl Accounts {
    /// Load a version of the players dataset from the private bucket and serve it. With no
    /// version named, the newest on the private channel is loaded.
    pub async fn load_players(&self, bucket: &Bucket, version: Option<&str>) -> Result<Loaded> {
        releases::load(&self.inner.load, &PLAYERS, bucket, version).await
    }

    /// The handle of each player given that may be shown, by pseudonym: its source lets it
    /// be shown, staff have not hidden it (as `hidden` names), and no claim of it hides it.
    /// Nobody's is shown while no players release is loaded.
    pub async fn shown_handles(
        &self,
        players: &[String],
        hidden: &[String],
    ) -> Result<BTreeMap<String, ShownHandle>> {
        let pool = self.inner.db.pool();
        let Some(release) = releases::current(pool, &PLAYERS).await? else {
            return Ok(BTreeMap::new());
        };
        let shown = sqlx::query!(
            r#"SELECT player_id, handle, handle_claimant(source, handle) AS "claimant?"
               FROM players
               WHERE release = $1 AND player_id = ANY ($2) AND show_handle
                 AND handle <> ALL ($3) AND NOT claims_hide(source, handle)"#,
            release,
            players,
            hidden
        )
        .fetch_all(pool)
        .await?;
        Ok(shown
            .into_iter()
            .map(|row| {
                let handle = ShownHandle {
                    handle: row.handle,
                    claimant: row.claimant.map(UserId),
                };
                (row.player_id, handle)
            })
            .collect())
    }

    /// The address of a handle's profile page at its source, with `{handle}` where the
    /// handle goes; none where the served players release gives the source none, or none is
    /// loaded.
    pub(crate) async fn profile_address(&self, source: &str) -> Result<Option<String>> {
        let pool = self.inner.db.pool();
        let Some(release) = releases::current(pool, &PLAYERS).await? else {
            return Ok(None);
        };
        let address = sqlx::query_scalar!(
            "SELECT profile_url FROM player_sources WHERE release = $1 AND source = $2",
            release,
            source
        )
        .fetch_optional(pool)
        .await?;
        Ok(address.filter(|address| !address.is_empty()))
    }

    /// The sources the served players release gives a profile page, in order of their ids,
    /// with the release they were read from; a refusal while no players release is loaded.
    pub(crate) async fn verifiable_sources(&self) -> Result<(String, Vec<HandleSource>)> {
        let pool = self.inner.db.pool();
        let release = releases::served(pool, &PLAYERS).await?;
        let sources = sqlx::query_as!(
            HandleSource,
            "SELECT source, title, games, profile_url FROM player_sources \
             WHERE release = $1 AND profile_url <> '' ORDER BY source",
            release
        )
        .fetch_all(pool)
        .await?;
        Ok((release, sources))
    }

    /// The accounts staff closed that are not yet erased, whose public content nobody else
    /// is shown.
    pub async fn closed(&self) -> Result<Vec<UserId>> {
        let closed: Vec<Uuid> = sqlx::query_scalar!(r#"SELECT closed_accounts() AS "user_id!""#)
            .fetch_all(self.inner.db.pool())
            .await?;
        Ok(closed.into_iter().map(UserId).collect())
    }
}
