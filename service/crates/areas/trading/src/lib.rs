//! The trading area: a trade one person offers another, and its answer.
//!
//! A trade is offered only to someone the proposer shares a group with: open trading between
//! strangers waits until it has been decided on. It names what each side gives, copies of a
//! product or money, and a note, which passes moderation before the other side sees it. The
//! service keeps the agreement and nothing more: when a trade is accepted, each side's devices
//! write it into their own books, which the service cannot read.

#![forbid(unsafe_code)]

use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::request::{Body, InPath};
use riffle_service_kernel::{
    Actor, Database, Moderated, Problem, Result, Shown, UserData, UserId, db,
};
use riffle_service_limits::Limiter;
use riffle_service_moderation::{Moderation, Verdict};
use riffle_service_notifications::{Notice, Notifications};
use riffle_service_social::Social;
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
pub const AREA: &str = "trading";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// The kind of shown text the area holds: a trade's note.
pub const TRADE: &str = "trading.trade";

/// The kinds of notice the area sends.
pub const OFFERED: &str = "trading.offered";
pub const ANSWERED: &str = "trading.answered";

/// The most lines one trade has.
const MOST_LINES: usize = 200;

/// The trading area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Trading {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    social: Social,
    moderation: Moderation,
    notifications: Notifications,
}

/// One thing a side gives: copies of a product, or an amount of money.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TradeLine {
    /// `proposer` or `counterparty`: who gives it.
    pub side: String,
    pub product_id: Option<String>,
    pub qty: Option<i32>,
    pub finish: Option<String>,
    pub condition: Option<String>,
    pub grade: Option<String>,
    /// A decimal written out, so no digit is lost.
    pub cash_amount: Option<String>,
    pub currency: Option<String>,
}

/// A trade to offer.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewTrade {
    pub counterparty_id: UserId,
    #[serde(default)]
    pub note: String,
    pub lines: Vec<TradeLine>,
}

/// A trade, as either side sees it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TradeView {
    pub trade_id: Uuid,
    pub proposer_id: Uuid,
    pub counterparty_id: Uuid,
    /// `offered`, `accepted`, `declined`, or `withdrawn`.
    pub state: String,
    pub note: String,
    /// `shown`, or `held` while the note waits for moderation, which only the proposer sees.
    pub moderation: String,
    #[serde(with = "time::serde::rfc3339")]
    pub offered_at: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub answered_at: Option<OffsetDateTime>,
    pub lines: Vec<TradeLine>,
}

/// An answer to a trade: the other side accepts or declines it, and its proposer withdraws it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
#[schema(as = TradeAnswer)]
pub struct Answer {
    /// `accepted`, `declined`, or `withdrawn`.
    pub state: String,
}

/// Which trades to read.
enum Which {
    One(Uuid),
    Newest,
    Every,
}

struct TradeRow {
    trade_id: Uuid,
    proposer_id: Uuid,
    counterparty_id: Uuid,
    state: String,
    note: String,
    moderation: String,
    offered_at: OffsetDateTime,
    answered_at: Option<OffsetDateTime>,
}

impl Trading {
    /// The area over a database.
    pub fn new(
        database: &DatabaseSettings,
        social: Social,
        moderation: Moderation,
        notifications: Notifications,
    ) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                social,
                moderation,
                notifications,
            }),
        })
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }

    /// The area's routes, to be served under `/v1/trading`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(list_trades, offer))
            .routes(routes!(read_trade))
            .routes(routes!(answer))
            .with_state(self.clone())
    }
}

/// The trades the transaction may read, newest first, each with its lines: one, or every
/// one, or the newest hundred.
async fn trades(tx: &mut PgConnection, which: Which) -> Result<Vec<TradeView>> {
    let (trade, most) = match which {
        Which::One(trade) => (Some(trade), 1),
        Which::Newest => (None, 100),
        Which::Every => (None, i64::MAX),
    };
    let rows = sqlx::query_as!(
        TradeRow,
        "SELECT trade_id, proposer_id, counterparty_id, state, note, moderation, offered_at, answered_at \
         FROM trades WHERE ($1::uuid IS NULL OR trade_id = $1) ORDER BY offered_at DESC LIMIT $2",
        trade,
        most
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut views = Vec::with_capacity(rows.len());
    for row in rows {
        let lines = sqlx::query_as!(
            TradeLine,
            "SELECT side, product_id, qty, finish, condition, grade, cash_amount::text, currency \
             FROM trade_lines WHERE trade_id = $1 ORDER BY line",
            row.trade_id
        )
        .fetch_all(&mut *tx)
        .await?;
        views.push(TradeView {
            trade_id: row.trade_id,
            proposer_id: row.proposer_id,
            counterparty_id: row.counterparty_id,
            state: row.state,
            note: row.note,
            moderation: row.moderation,
            offered_at: row.offered_at,
            answered_at: row.answered_at,
            lines,
        });
    }
    Ok(views)
}

/// The trades the reader offered or was offered, newest first.
#[utoipa::path(get, path = "/trades", tag = "trading", responses((status = 200, body = [TradeView])))]
async fn list_trades(State(area): State<Trading>, actor: Actor) -> Result<Json<Vec<TradeView>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    Ok(Json(trades(&mut tx, Which::Newest).await?))
}

/// A trade the reader offered or was offered.
#[utoipa::path(get, path = "/trades/{trade_id}", tag = "trading",
    params(("trade_id" = Uuid, Path, description = "The trade.")), responses((status = 200, body = TradeView)))]
async fn read_trade(
    State(area): State<Trading>,
    actor: Actor,
    InPath(trade_id): InPath<Uuid>,
) -> Result<Json<TradeView>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let found = trades(&mut tx, Which::One(trade_id)).await?.pop();
    found.map(Json).ok_or_else(Problem::not_found)
}

/// Offer a trade to someone the reader shares a group with. They are told once its note has
/// passed moderation.
#[utoipa::path(post, path = "/trades", tag = "trading", request_body = NewTrade,
    responses((status = 201, body = TradeView)))]
async fn offer(
    State(area): State<Trading>,
    actor: Actor,
    Body(new): Body<NewTrade>,
) -> Result<(StatusCode, Json<TradeView>)> {
    if new.lines.is_empty() || new.lines.len() > MOST_LINES || new.note.chars().count() > 2000 {
        return Err(Problem::invalid(
            "trading.trade_malformed",
            "A trade has one to two hundred lines and a short note.",
        ));
    }
    let counterparty = new.counterparty_id;
    if counterparty == actor.user
        || !area
            .inner
            .social
            .share_a_group(actor.user, counterparty)
            .await?
    {
        return Err(Problem::not_found());
    }
    let trade_id = Uuid::now_v7();
    let verdict = match new.note.trim() {
        "" => Verdict::Shown,
        note => {
            area.inner
                .moderation
                .check(actor.user, TRADE, trade_id, note)
                .await?
        }
    };
    let mut tx = area.inner.db.acting_as(&actor).await?;
    sqlx::query!(
        "INSERT INTO trades (trade_id, proposer_id, counterparty_id, note, moderation) VALUES ($1, $2, $3, $4, $5)",
        trade_id,
        actor.user.0,
        counterparty.0,
        new.note.trim(),
        if verdict == Verdict::Held {
            "held"
        } else {
            "shown"
        }
    )
    .execute(&mut *tx)
    .await?;
    for (line, given) in new.lines.iter().enumerate() {
        let written = sqlx::query!(
            "INSERT INTO trade_lines (trade_id, line, side, product_id, qty, finish, condition, grade, \
             cash_amount, currency) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::text::numeric, $10)",
            trade_id,
            line as i32,
            given.side,
            given.product_id,
            given.qty,
            given.finish,
            given.condition,
            given.grade,
            given.cash_amount,
            given.currency
        )
        .execute(&mut *tx)
        .await;
        if let Err(sqlx::Error::Database(error)) = &written
            && matches!(error.code().as_deref(), Some("23514" | "22P02"))
        {
            return Err(Problem::invalid(
                "trading.line_malformed",
                "A line gives copies of a product, or an amount of money, from one side.",
            )
            .with("line", line as u64));
        }
        written?;
    }
    let trade = trades(&mut tx, Which::One(trade_id))
        .await?
        .pop()
        .ok_or_else(Problem::not_found)?;
    tx.commit().await?;
    if verdict == Verdict::Shown {
        let notice = Notice {
            kind: OFFERED,
            payload: json!({ "trade_id": trade_id }),
            summary: "Someone offered you a trade.".to_owned(),
        };
        area.inner
            .notifications
            .notify(counterparty, &notice)
            .await?;
    }
    Ok((StatusCode::CREATED, Json(trade)))
}

/// Answer an offered trade: accept or decline one offered to the reader, or withdraw one the
/// reader offered. The other side is told.
#[utoipa::path(put, path = "/trades/{trade_id}/state", tag = "trading",
    params(("trade_id" = Uuid, Path, description = "The trade.")), request_body = Answer,
    responses((status = 200, body = TradeView)))]
async fn answer(
    State(area): State<Trading>,
    actor: Actor,
    InPath(trade_id): InPath<Uuid>,
    Body(answer): Body<Answer>,
) -> Result<Json<TradeView>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let trade = trades(&mut tx, Which::One(trade_id))
        .await?
        .pop()
        .ok_or_else(Problem::not_found)?;
    let proposer = trade.proposer_id == actor.user.0;
    let allowed = match answer.state.as_str() {
        "accepted" | "declined" => !proposer,
        "withdrawn" => proposer,
        _ => false,
    };
    if !allowed {
        return Err(Problem::invalid(
            "trading.answer_unknown",
            "The other side accepts or declines a trade, and its proposer withdraws it.",
        ));
    }
    if trade.state != "offered" {
        return Err(Problem::conflict(
            "trading.answered",
            "The trade has been answered.",
        ));
    }
    sqlx::query!(
        "UPDATE trades SET state = $2, answered_at = now() WHERE trade_id = $1 AND state = 'offered'",
        trade_id,
        answer.state
    )
    .execute(&mut *tx)
    .await?;
    let trade = trades(&mut tx, Which::One(trade_id))
        .await?
        .pop()
        .ok_or_else(Problem::not_found)?;
    tx.commit().await?;
    let other = if proposer {
        trade.counterparty_id
    } else {
        trade.proposer_id
    };
    let notice = Notice {
        kind: ANSWERED,
        payload: json!({ "trade_id": trade_id, "state": trade.state }),
        summary: format!("A trade was {}.", trade.state),
    };
    area.inner
        .notifications
        .notify(UserId(other), &notice)
        .await?;
    Ok(Json(trade))
}

#[async_trait]
impl UserData for Trading {
    fn area(&self) -> &'static str {
        AREA
    }

    /// Every trade the user offered or was offered, with its lines.
    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let trades = trades(&mut tx, Which::Every).await?;
        Ok(json!({ "trades": trades }))
    }

    /// Every trade the user was a side of goes, with its lines.
    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        sqlx::query!(
            "DELETE FROM trades WHERE proposer_id = $1 OR counterparty_id = $1",
            user.0
        )
        .execute(erasure)
        .await?;
        Ok(())
    }
}

#[async_trait]
impl Moderated for Trading {
    fn kinds(&self) -> &'static [&'static str] {
        &[TRADE]
    }

    async fn shown(&self, _kind: &str, id: Uuid) -> Result<Option<Shown>> {
        let mut tx = self.inner.db.moderating().await?;
        let found = sqlx::query!(
            "SELECT proposer_id, note FROM trades WHERE trade_id = $1",
            id
        )
        .fetch_optional(&mut *tx)
        .await?;
        Ok(found.map(|row| Shown {
            author: UserId(row.proposer_id),
            text: row.note,
        }))
    }

    async fn hide(&self, _kind: &str, id: Uuid) -> Result<()> {
        self.moderate(
            id,
            "UPDATE trades SET moderation = 'hidden' WHERE trade_id = $1",
        )
        .await
    }

    async fn restore(&self, _kind: &str, id: Uuid) -> Result<()> {
        self.moderate(
            id,
            "UPDATE trades SET moderation = 'shown' WHERE trade_id = $1",
        )
        .await
    }

    /// A removed note is cleared, and the trade it was on is shown again without it.
    async fn remove(&self, _kind: &str, id: Uuid) -> Result<()> {
        self.moderate(
            id,
            "UPDATE trades SET note = '', moderation = 'shown' WHERE trade_id = $1",
        )
        .await
    }
}

impl Trading {
    async fn moderate(&self, id: Uuid, statement: &'static str) -> Result<()> {
        let mut tx = self.inner.db.moderating().await?;
        sqlx::query(statement).bind(id).execute(&mut *tx).await?;
        Ok(tx.commit().await?)
    }
}
