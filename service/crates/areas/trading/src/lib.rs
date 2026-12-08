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
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Body, InPath, InQuery, bounded};
use riffle_service_kernel::{
    Actor, Database, Moderated, Problem, Result, Shown, UserData, UserId, db,
};
use riffle_service_limits::Limiter;
use riffle_service_moderation::{Moderation, Visibility};
use riffle_service_notifications::{Notice, kinds};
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

/// The most lines one trade has.
const MOST_LINES: usize = 200;

/// The most letters a trade's note has.
const NOTE_MOST: usize = 2000;

/// The most letters a product's id, and a finish, condition, or grade, have.
const PRODUCT_MOST: usize = 100;
const QUALITY_MOST: usize = 40;

/// The trading area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Trading {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    social: Social,
    moderation: Moderation,
}

/// One thing a side gives: copies of a product, or an amount of money.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TradeLine {
    /// `proposer` or `counterparty`: who gives it.
    pub side: String,
    /// The product given, for copies of one, up to a hundred letters.
    #[schema(max_length = 100)]
    pub product_id: Option<String>,
    /// How many copies, one or more.
    #[schema(minimum = 1)]
    pub qty: Option<i32>,
    /// The copies' finish, such as `foil`, up to forty letters.
    #[schema(max_length = 40)]
    pub finish: Option<String>,
    /// The copies' condition, such as `near_mint`, up to forty letters.
    #[schema(max_length = 40)]
    pub condition: Option<String>,
    /// The copies' grade from a grading service, up to forty letters.
    #[schema(max_length = 40)]
    pub grade: Option<String>,
    /// An amount of money, above zero, as a decimal written out so no digit is lost: up to
    /// twelve digits, then up to six after the point.
    pub cash_amount: Option<String>,
    /// The money's currency, as its three-letter code, such as `USD`.
    #[schema(min_length = 3, max_length = 3)]
    pub currency: Option<String>,
}

impl TradeLine {
    /// Whether the line gives copies of a product or an amount of money from one side, whole,
    /// as the database's own check will hold it to.
    fn is_whole(&self) -> bool {
        let side = matches!(self.side.as_str(), "proposer" | "counterparty");
        let short = |text: &Option<String>, most: usize| {
            text.as_deref()
                .is_none_or(|text| bounded("line", text, most).is_ok())
        };
        let product = match (&self.product_id, self.qty) {
            (Some(_), Some(qty)) => {
                qty > 0 && self.cash_amount.is_none() && self.currency.is_none()
            }
            _ => false,
        };
        let money = match (&self.cash_amount, &self.currency) {
            (Some(amount), Some(currency)) => {
                self.product_id.is_none()
                    && self.qty.is_none()
                    && [&self.finish, &self.condition, &self.grade]
                        .iter()
                        .all(|quality| quality.is_none())
                    && amount_well_formed(amount)
                    && currency.len() == 3
                    && currency.chars().all(|letter| letter.is_ascii_uppercase())
            }
            _ => false,
        };
        side && (product || money)
            && short(&self.product_id, PRODUCT_MOST)
            && [&self.finish, &self.condition, &self.grade]
                .iter()
                .all(|quality| short(quality, QUALITY_MOST))
    }
}

/// Whether an amount is a decimal above zero that the database keeps whole: up to twelve
/// digits before the point and six after.
fn amount_well_formed(amount: &str) -> bool {
    let (whole, part) = amount.split_once('.').unwrap_or((amount, ""));
    let digits = |text: &str, most: usize| {
        text.len() <= most && text.chars().all(|digit| digit.is_ascii_digit())
    };
    let above_zero = amount.chars().any(|digit| ('1'..='9').contains(&digit));
    !whole.is_empty() && digits(whole, 12) && digits(part, 6) && above_zero
}

/// A trade to offer.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewTrade {
    /// Whom it is offered to: someone the proposer shares a group with.
    pub counterparty_id: UserId,
    /// A note for the other side, up to two thousand letters.
    #[serde(default)]
    #[schema(max_length = 2000)]
    pub note: String,
    /// What each side gives, one to two hundred lines.
    #[schema(min_items = 1, max_items = 200)]
    pub lines: Vec<TradeLine>,
}

/// A trade, as either side sees it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TradeView {
    /// The trade's id.
    pub trade_id: Uuid,
    /// Who offered it.
    pub proposer_id: Uuid,
    /// Whom it was offered to.
    pub counterparty_id: Uuid,
    /// `offered`, `accepted`, `declined`, or `withdrawn`.
    pub state: String,
    /// The proposer's note.
    pub note: String,
    /// `shown`, or `held` while the note waits for moderation, which only the proposer sees.
    pub moderation: String,
    /// When it was offered.
    #[serde(with = "time::serde::rfc3339")]
    pub offered_at: OffsetDateTime,
    /// When it was answered, if it has been.
    #[serde(with = "time::serde::rfc3339::option")]
    pub answered_at: Option<OffsetDateTime>,
    /// What each side gives.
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
    /// A page, newest first: the trades offered before one, or the newest, and how many.
    Before(Option<Uuid>, i64),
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
    ) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                social,
                moderation,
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

/// The trades the transaction may read, newest first, each with its lines: one, a page, or
/// every one. A trade's id grows with the time it was offered, so it orders them.
async fn trades(tx: &mut PgConnection, which: Which) -> Result<Vec<TradeView>> {
    let (trade, before, most) = match which {
        Which::One(trade) => (Some(trade), None, 1),
        Which::Before(before, most) => (None, before, most),
        Which::Every => (None, None, i64::MAX),
    };
    let rows = sqlx::query_as!(
        TradeRow,
        "SELECT trade_id, proposer_id, counterparty_id, state, note, moderation, offered_at, answered_at \
         FROM trades WHERE ($1::uuid IS NULL OR trade_id = $1) AND ($2::uuid IS NULL OR trade_id < $2) \
         ORDER BY trade_id DESC LIMIT $3",
        trade,
        before,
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
#[utoipa::path(get, path = "/trades", tag = "trading", params(PageRequest),
    responses((status = 200, body = Page<TradeView>)))]
async fn list_trades(
    State(area): State<Trading>,
    actor: Actor,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<TradeView>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let listed = trades(
        &mut tx,
        Which::Before(page.after::<Uuid>()?, page.size() + 1),
    )
    .await?;
    Ok(Json(Page::new(listed, page.size(), |trade| trade.trade_id)))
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
#[utoipa::path(post, path = "/trades", tag = "trading", params(Key), request_body = NewTrade,
    responses((status = 201, body = TradeView)))]
async fn offer(
    State(area): State<Trading>,
    actor: Actor,
    key: Key,
    Body(new): Body<NewTrade>,
) -> Result<Response> {
    let note = match new.note.trim() {
        "" => String::new(),
        note => bounded("note", note, NOTE_MOST)?.to_owned(),
    };
    if new.lines.is_empty() || new.lines.len() > MOST_LINES {
        return Err(Problem::invalid(
            "trading.trade_malformed",
            "A trade has one to two hundred lines and a short note.",
        ));
    }
    if let Some(line) = new.lines.iter().position(|line| !line.is_whole()) {
        return Err(Problem::invalid(
            "trading.line_malformed",
            "A line gives copies of a product, or an amount of money, from one side.",
        )
        .with("line", line));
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
    let (proposer, moderation) = (actor.user, area.inner.moderation.clone());
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let offered = once(&mut tx, &actor, &key, new, StatusCode::CREATED, move |tx, new| {
        Box::pin(async move {
            let trade_id = Uuid::now_v7();
            let visibility = match note.as_str() {
                "" => Visibility::Shown,
                note => moderation.gate(tx, proposer, TRADE, trade_id, note).await?,
            };
            sqlx::query!(
                "INSERT INTO trades (trade_id, proposer_id, counterparty_id, note, moderation) VALUES ($1, $2, $3, $4, $5)",
                trade_id,
                proposer.0,
                counterparty.0,
                note,
                visibility.as_str()
            )
            .execute(&mut **tx)
            .await?;
            for (line, given) in (0..).zip(&new.lines) {
                sqlx::query!(
                    "INSERT INTO trade_lines (trade_id, line, side, product_id, qty, finish, condition, grade, \
                     cash_amount, currency) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9::text::numeric, $10)",
                    trade_id,
                    line,
                    given.side,
                    given.product_id,
                    given.qty,
                    given.finish,
                    given.condition,
                    given.grade,
                    given.cash_amount,
                    given.currency
                )
                .execute(&mut **tx)
                .await?;
            }
            // A held note keeps the trade its proposer's alone, so the other side is told once
            // a person has shown it.
            if visibility == Visibility::Shown {
                let notice = Notice {
                    kind: &kinds::TRADE_OFFERED,
                    payload: json!({ "trade_id": trade_id }),
                };
                riffle_service_notifications::notice(tx, counterparty, &notice).await?;
            }
            trades(tx, Which::One(trade_id))
                .await?
                .pop()
                .ok_or_else(Problem::not_found)
        })
    })
    .await?;
    tx.commit().await?;
    Ok(offered)
}

/// Answer an offered trade: accept or decline one offered to the reader, or withdraw one the
/// reader offered. The other side is told.
#[utoipa::path(put, path = "/trades/{trade_id}/state", tag = "trading",
    params(("trade_id" = Uuid, Path, description = "The trade."), Key), request_body = Answer,
    responses((status = 200, body = TradeView)))]
async fn answer(
    State(area): State<Trading>,
    actor: Actor,
    key: Key,
    InPath(trade_id): InPath<Uuid>,
    Body(answer): Body<Answer>,
) -> Result<Response> {
    let reader = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let answered = once(&mut tx, &actor, &key, answer, StatusCode::OK, move |tx, answer| {
        Box::pin(async move {
            let trade = trades(tx, Which::One(trade_id))
                .await?
                .pop()
                .ok_or_else(Problem::not_found)?;
            let proposer = trade.proposer_id == reader.0;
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
            .execute(&mut **tx)
            .await?;
            let other = if proposer {
                trade.counterparty_id
            } else {
                trade.proposer_id
            };
            let notice = Notice {
                kind: &kinds::TRADE_ANSWERED,
                payload: json!({ "trade_id": trade_id, "state": answer.state }),
            };
            riffle_service_notifications::notice(tx, UserId(other), &notice).await?;
            trades(tx, Which::One(trade_id))
                .await?
                .pop()
                .ok_or_else(Problem::not_found)
        })
    })
    .await?;
    tx.commit().await?;
    Ok(answered)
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

    /// Every trade the user was a side of goes, with its lines, and so do their keys.
    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        sqlx::query!(
            "DELETE FROM trades WHERE proposer_id = $1 OR counterparty_id = $1",
            user.0
        )
        .execute(&mut *erasure)
        .await?;
        Ok(db::delete_owned(erasure, &["outbox", "idempotency_keys"], user).await?)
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
