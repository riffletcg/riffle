//! The play area: tables people sit at, invitations to them, drafts dealt by the engine,
//! the result each player records, and a player's rank readings and game logs, synced from
//! their devices.
//!
//! A table is seen only by whoever is at it. A draft is dealt by the engine through its
//! public interface, from a seed and the picks made, so the service holds no rules of its
//! own; a seat nobody takes is a bot's, which picks as the engine's `random` policy does, and
//! so is the seat of someone who keeps the draft waiting longer than its timer.

#![forbid(unsafe_code)]

pub mod draft;
mod ranks;
mod tables;

use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::HeaderMap;
use riffle_service_changes::Synced;
use riffle_service_consented::{self as consented, Feed, Shared};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::InQuery;
use riffle_service_kernel::{Database, Result, SpaceId, UserData, UserId, db};
use riffle_service_limits::Limiter;
use riffle_service_outbox::{Consumer, Event};
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

pub use ranks::Reading;
pub use tables::{DraftView, NewTable, Pick, PlayerView, Reported, TableView};

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "play";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// The kinds of row the area syncs.
const ENTITIES: &[&str] = &["rank_readings", "game_logs"];

/// The play area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Play {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    feed: Option<Feed>,
}

impl Play {
    /// The area over a database, with the consented feed when this copy keeps one.
    pub fn new(
        database: &DatabaseSettings,
        feed: Option<Feed>,
    ) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner { db, feed }),
        })
    }

    /// The draft at a table as it stands for a user's seat: what a stream overlay shows of
    /// it.
    pub async fn draft_for(&self, user: UserId, table_id: Uuid) -> Result<DraftView> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let (dealt, cube, seat) = tables::dealt(&mut tx, user, table_id).await?;
        let view = tables::shown(&dealt, &cube, seat)?;
        tx.commit().await?;
        Ok(view)
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// The area's routes, to be served under `/v1/play`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(tables::create_table))
            .routes(routes!(tables::read_table))
            .routes(routes!(tables::invite))
            .routes(routes!(tables::take_seat))
            .routes(routes!(tables::start))
            .routes(routes!(tables::read_draft))
            .routes(routes!(tables::pick))
            .routes(routes!(tables::report))
            .routes(routes!(ranks::latest))
            .routes(routes!(consented_feed))
            .with_state(self.clone())
    }
}

#[async_trait]
impl UserData for Play {
    fn area(&self) -> &'static str {
        AREA
    }

    /// The tables the user hosts or sat at, their invitations, their results, and the rank
    /// readings and game logs their devices saved, sealed ones as their ciphertext.
    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let exported = sqlx::query_scalar!(
            r#"SELECT jsonb_build_object(
                'hosted', (SELECT coalesce(jsonb_agg(to_jsonb(t) - 'host_id' ORDER BY created_at), '[]')
                    FROM play_tables t WHERE host_id = $1),
                'seats', (SELECT coalesce(jsonb_agg(jsonb_build_object('table_id', table_id, 'seat', seat,
                    'joined_at', joined_at) ORDER BY joined_at), '[]') FROM players WHERE user_id = $1),
                'invitations', (SELECT coalesce(jsonb_agg(jsonb_build_object('table_id', table_id,
                    'invited_at', invited_at) ORDER BY invited_at), '[]') FROM invitations WHERE invitee_id = $1),
                'results', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'user_id' ORDER BY reported_at), '[]')
                    FROM results r WHERE user_id = $1),
                'rank_readings', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]')
                    FROM rank_readings r WHERE space_id = $1),
                'game_logs', (SELECT coalesce(jsonb_agg(to_jsonb(r) - 'space_id' ORDER BY number), '[]')
                    FROM game_logs r WHERE space_id = $1)
            ) AS "exported!""#,
            user.0
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    /// The user's results and invitations go, a bot takes each seat they sat in, the tables
    /// they host go with everything at them, and so does every row their devices saved, with
    /// what the area still had to tell them, the results it kept for their retries, and the
    /// results they shared.
    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        for statement in [
            "DELETE FROM outbox WHERE user_id = $1",
            "DELETE FROM idempotency_keys WHERE user_id = $1",
            "DELETE FROM results WHERE user_id = $1",
            "DELETE FROM invitations WHERE invitee_id = $1",
            "UPDATE players SET user_id = NULL WHERE user_id = $1",
            "DELETE FROM play_tables WHERE host_id = $1",
        ] {
            sqlx::query(statement)
                .bind(user.0)
                .execute(&mut *erasure)
                .await?;
        }
        if let Some(feed) = &self.inner.feed {
            feed.erase(erasure, user).await?;
        }
        riffle_service_changes::erase(erasure, SpaceId::from(user), ENTITIES).await
    }
}

/// Deletes the results a person shared when they stop sharing them.
#[async_trait]
impl Consumer for Play {
    fn name(&self) -> &'static str {
        "play.withdraw"
    }

    async fn consume(&self, event: &Event) -> Result<()> {
        consented::withdraw(self.inner.feed.as_ref(), &self.inner.db, event).await
    }
}

#[async_trait]
impl Synced for Play {
    fn area(&self) -> &'static str {
        AREA
    }

    fn entities(&self) -> &'static [&'static str] {
        ENTITIES
    }

    fn database(&self) -> &Database {
        &self.inner.db
    }
}

/// The results people chose to share with Riffle's database, for the platform's read-only
/// token.
#[utoipa::path(get, path = "/consented", tag = "play", params(PageRequest),
    responses((status = 200, body = Page<Shared>)))]
async fn consented_feed(
    State(area): State<Play>,
    headers: HeaderMap,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<Shared>>> {
    let page =
        riffle_service_consented::serve(area.inner.feed.as_ref(), &area.inner.db, &headers, &page);
    Ok(Json(page.await?))
}
