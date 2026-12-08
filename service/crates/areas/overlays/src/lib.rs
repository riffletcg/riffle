//! The overlays area: pages a streamer adds to a broadcast.
//!
//! An overlay shows one of its owner's readable lists, or their own seat in a draft, as it
//! changes. Each is made for one channel and is off until its owner turns it on; it is read
//! with a token of its own, which is shown once, so a broadcast tool holds nothing that signs
//! anyone in. A list that moderation holds or hides is not shown, and an overlay shows nothing
//! of anyone else at a table.
//!
//! Overlays put a person's words in front of a broadcast's audience, so none is made or shown
//! while the lists area's public content is off (ADR 0030). An owner can still see and delete
//! the overlays they have.

#![forbid(unsafe_code)]

use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::request::{Body, InPath, bounded};
use riffle_service_kernel::{Actor, Database, Problem, Result, UserData, UserId, db, secret};
use riffle_service_limits::Limiter;
use riffle_service_lists::{Lists, SharedList};
use riffle_service_play::{DraftView, Play};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "overlays";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// The prefix of an overlay's token.
const TOKEN: &str = "rfo";

/// The most letters a channel's name has.
const MOST_CHANNEL: usize = 100;

/// The most characters a list's id has: sync takes none longer.
const MOST_LIST_ID: usize = 200;

/// The overlays area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Overlays {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    lists: Lists,
    play: Play,
}

/// An overlay to make.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewOverlay {
    /// The channel it is for, as its owner names it, up to a hundred letters.
    #[schema(max_length = 100)]
    pub channel: String,
    /// `list` or `draft`.
    pub kind: String,
    /// For a list, `{"list_id": …}`; for a draft, `{"table_id": …}`.
    #[schema(value_type = Object)]
    pub sources: Value,
}

/// An overlay, as its owner sees it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct OverlayView {
    /// The overlay's id.
    pub overlay_id: Uuid,
    /// The channel it is for.
    pub channel: String,
    /// `list` or `draft`.
    pub kind: String,
    /// What it shows: `{"list_id": …}` or `{"table_id": …}`.
    #[schema(value_type = Object)]
    pub sources: Value,
    /// Whether its token shows anything now.
    pub enabled: bool,
    /// When it was made.
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// A new overlay, with its token, shown only now.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Made {
    /// The overlay, as its owner sees it.
    pub overlay: OverlayView,
    /// The overlay's secret, which reads what it shows.
    pub token: String,
    /// The path a broadcast tool reads it from.
    pub path: String,
}

/// Turning an overlay on or off.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Switch {
    /// On or off.
    pub enabled: bool,
}

/// What an overlay shows now.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Live {
    List { list: Box<SharedList> },
    Draft { draft: DraftView },
}

impl Overlays {
    /// The area over a database.
    pub fn new(
        database: &DatabaseSettings,
        lists: Lists,
        play: Play,
    ) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner { db, lists, play }),
        })
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// The area's routes, to be served under `/v1/overlays`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(list_overlays, make))
            .routes(routes!(switch, remove))
            .routes(routes!(live))
            .with_state(self.clone())
    }
}

/// The reader's overlays.
#[utoipa::path(get, path = "/own", tag = "overlays", responses((status = 200, body = [OverlayView])))]
async fn list_overlays(
    State(area): State<Overlays>,
    actor: Actor,
) -> Result<Json<Vec<OverlayView>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let overlays = sqlx::query_as!(
        OverlayView,
        "SELECT overlay_id, channel, kind, sources, enabled, created_at FROM overlays WHERE user_id = $1 \
         ORDER BY created_at",
        actor.user.0
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(overlays))
}

/// Make an overlay of one of the reader's lists or draft seats, off until it is turned on.
///
/// This write takes no idempotency key, since keeping its answer to repeat would keep the
/// token itself where only its digest is kept. Sending it again makes a second overlay, which
/// stays off until its owner turns it on.
#[utoipa::path(post, path = "/own", tag = "overlays", request_body = NewOverlay,
    responses((status = 201, body = Made)))]
async fn make(
    State(area): State<Overlays>,
    actor: Actor,
    Body(new): Body<NewOverlay>,
) -> Result<(StatusCode, Json<Made>)> {
    area.inner.lists.public_content_on()?;
    let source = match new.kind.as_str() {
        "list" => new.sources["list_id"]
            .as_str()
            .map(|id| bounded("list_id", id, MOST_LIST_ID))
            .transpose()?
            .map(|id| json!({ "list_id": id })),
        "draft" => new.sources["table_id"]
            .as_str()
            .and_then(|id| id.parse::<Uuid>().ok())
            .map(|id| json!({ "table_id": id })),
        _ => None,
    };
    let channel = bounded("channel", &new.channel, MOST_CHANNEL)?;
    let Some(sources) = source else {
        return Err(Problem::invalid(
            "overlays.overlay_malformed",
            "An overlay shows a list by its id or a draft by its table's id.",
        ));
    };
    let token = secret::generate(TOKEN);
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let overlay = sqlx::query_as!(
        OverlayView,
        "INSERT INTO overlays (overlay_id, user_id, channel, kind, sources, token_sha256) \
         VALUES ($1, $2, $3, $4, $5, $6) RETURNING overlay_id, channel, kind, sources, enabled, created_at",
        Uuid::now_v7(),
        actor.user.0,
        channel,
        new.kind,
        sources,
        secret::digest(&token)
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    let path = format!("/v1/overlays/live/{token}");
    Ok((
        StatusCode::CREATED,
        Json(Made {
            overlay,
            token,
            path,
        }),
    ))
}

/// Turn one of the reader's overlays on or off.
#[utoipa::path(put, path = "/own/{overlay_id}", tag = "overlays",
    params(("overlay_id" = Uuid, Path, description = "The overlay."), Key), request_body = Switch,
    responses((status = 200, body = OverlayView)))]
async fn switch(
    State(area): State<Overlays>,
    actor: Actor,
    key: Key,
    InPath(overlay_id): InPath<Uuid>,
    Body(switch): Body<Switch>,
) -> Result<Response> {
    let user = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let switched = once(
        &mut tx,
        &actor,
        &key,
        switch,
        StatusCode::OK,
        move |tx, switch| {
            Box::pin(async move {
                sqlx::query_as!(
                    OverlayView,
                    "UPDATE overlays SET enabled = $3 WHERE overlay_id = $1 AND user_id = $2 \
             RETURNING overlay_id, channel, kind, sources, enabled, created_at",
                    overlay_id,
                    user.0,
                    switch.enabled
                )
                .fetch_optional(&mut **tx)
                .await?
                .ok_or_else(Problem::not_found)
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(switched)
}

/// Delete one of the reader's overlays; its token stops working.
#[utoipa::path(delete, path = "/own/{overlay_id}", tag = "overlays",
    params(("overlay_id" = Uuid, Path, description = "The overlay."), Key), responses((status = 204)))]
async fn remove(
    State(area): State<Overlays>,
    actor: Actor,
    key: Key,
    InPath(overlay_id): InPath<Uuid>,
) -> Result<Response> {
    let user = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let removed = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                sqlx::query!(
                    "DELETE FROM overlays WHERE overlay_id = $1 AND user_id = $2",
                    overlay_id,
                    user.0
                )
                .execute(&mut **tx)
                .await?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(removed)
}

/// What an overlay that is on shows now, for whoever holds its token.
#[utoipa::path(get, path = "/live/{token}", tag = "overlays",
    params(("token" = String, Path, description = "The overlay's token.")), responses((status = 200, body = Live)))]
async fn live(State(area): State<Overlays>, InPath(token): InPath<String>) -> Result<Json<Live>> {
    area.inner.lists.public_content_on()?;
    let mut tx = area.inner.db.presenting(&secret::digest(&token)).await?;
    let overlay = sqlx::query!(
        "SELECT user_id, kind, sources FROM overlays WHERE token_sha256 = kernel.presented()"
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::not_found)?;
    tx.commit().await?;
    let owner = UserId(overlay.user_id);
    let shown = match overlay.kind.as_str() {
        "list" => {
            let list_id = overlay.sources["list_id"].as_str().unwrap_or_default();
            let list = area.inner.lists.shown_list(owner, list_id).await?;
            list.map(|list| Live::List {
                list: Box::new(list),
            })
        }
        _ => {
            let table = overlay.sources["table_id"]
                .as_str()
                .and_then(|id| id.parse().ok());
            match table {
                Some(table) => Some(Live::Draft {
                    draft: area.inner.play.draft_for(owner, table).await?,
                }),
                None => None,
            }
        }
    };
    shown.map(Json).ok_or_else(Problem::not_found)
}

#[async_trait]
impl UserData for Overlays {
    fn area(&self) -> &'static str {
        AREA
    }

    /// The user's overlays, without their tokens' digests.
    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let exported = sqlx::query_scalar!(
            r#"SELECT jsonb_build_object('overlays', coalesce(jsonb_agg(to_jsonb(o) - 'user_id' - 'token_sha256'
                ORDER BY created_at), '[]')) AS "exported!" FROM overlays o WHERE user_id = $1"#,
            user.0
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        db::delete_owned(erasure, &["overlays", "outbox", "idempotency_keys"], user).await?;
        Ok(())
    }
}
