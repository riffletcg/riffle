//! What staff do: read the review queue and the reports, and decide. Staff rights need a
//! staff account signed in with a passkey. The reads go through a database role that sees
//! reports, the queue, and notices and nothing else, and each one is written to the access
//! log of the user whose text was read, before it is returned.

use axum::Json;
use axum::extract::State;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Body, InPath, InQuery};
use riffle_service_kernel::{Actor, Problem, Result, Tx, UserId, db};
use riffle_service_notifications::Notice;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{AREA, Moderation};

/// A text waiting for a person to look at it.
#[derive(Debug, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct QueueEntry {
    pub entry_id: Uuid,
    pub kind: String,
    pub target_id: Uuid,
    pub author_id: UserId,
    pub text: String,
    /// `first_texts`, `check`, `reports`, or `takedown`.
    pub reason: String,
    pub score: Option<f32>,
    /// `pending`, `approved`, or `removed`.
    pub state: String,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
}

/// A decision on a queue entry.
#[derive(Debug, Deserialize, ToSchema)]
pub struct Decision {
    /// `approve` to show the text again, or `remove` to delete it.
    pub decision: String,
}

/// One report, as staff read it.
#[derive(Debug, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct ReportView {
    pub report_id: Uuid,
    pub reporter_id: Option<UserId>,
    pub author_id: UserId,
    pub reason: String,
    pub text_reported: String,
    pub weight: i32,
    #[serde(with = "time::serde::rfc3339")]
    pub created_at: OffsetDateTime,
    pub upheld: Option<bool>,
}

/// Which thing's reports to read.
#[derive(Debug, Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct ReportsOf {
    pub kind: String,
    pub target_id: Uuid,
}

/// A copyright notice, as staff read it.
#[derive(Debug, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct TakedownView {
    pub takedown_id: Uuid,
    pub kind: String,
    pub target_id: Uuid,
    pub author_id: Option<UserId>,
    pub claimant_name: String,
    pub claimant_email: String,
    pub work: String,
    pub statement: String,
    #[serde(with = "time::serde::rfc3339")]
    pub received_at: OffsetDateTime,
    /// `received`, `upheld`, `rejected`, or `countered`.
    pub state: String,
    pub counter_notice: Option<String>,
}

/// A decision on a copyright notice.
#[derive(Debug, Deserialize, ToSchema)]
pub struct TakedownDecision {
    pub upheld: bool,
}

const ENTRY: &str = "entry_id, kind, target_id, author_id, text, reason, score, state, created_at";

impl Moderation {
    /// A transaction as the staff role, for a request that has staff rights.
    async fn as_staff(&self, actor: &Actor) -> Result<Tx> {
        if !actor.is_staff() {
            return Err(Problem::forbidden());
        }
        let mut tx = self.inner.staff.begin().await?;
        db::enter(&mut tx, AREA).await?;
        Ok(tx)
    }

    /// Write a staff read or decision to the access log of each user it touched, once each.
    async fn logged(&self, staff: &Actor, mut subjects: Vec<UserId>, action: &str) -> Result<()> {
        subjects.sort_by_key(|subject| subject.0);
        subjects.dedup();
        for subject in subjects {
            self.inner
                .accounts
                .record_staff_access(staff.user, subject, action)
                .await?;
        }
        Ok(())
    }

    /// Carry a decision out where the text lives, settle the reports on it, bring the
    /// author's trust level up to date, and tell the author.
    async fn settle(
        &self,
        kind: &str,
        target_id: Uuid,
        author: UserId,
        removed: bool,
    ) -> Result<()> {
        let holder = self.holder(kind)?;
        if removed {
            holder.remove(kind, target_id).await?;
        } else {
            holder.restore(kind, target_id).await?;
        }
        sqlx::query!(
            "UPDATE reports SET resolved_at = now(), upheld = $3 \
             WHERE kind = $1 AND target_id = $2 AND resolved_at IS NULL",
            kind,
            target_id,
            removed
        )
        .execute(self.inner.db.pool())
        .await?;
        self.refresh_trust(author).await?;
        let decision = if removed { "removed" } else { "approved" };
        let notice = Notice {
            kind: "moderation.decision",
            payload: serde_json::json!({ "kind": kind, "target_id": target_id, "decision": decision }),
            summary: format!("Something you wrote on Riffle was reviewed and {decision}."),
        };
        self.inner.notifications.notify(author, &notice).await
    }
}

/// The texts waiting for a decision, oldest first.
#[utoipa::path(
    get,
    path = "/staff/queue",
    tag = "moderation",
    params(PageRequest),
    responses((status = 200, body = Page<QueueEntry>))
)]
pub(crate) async fn list_queue(
    State(area): State<Moderation>,
    actor: Actor,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<QueueEntry>>> {
    let mut tx = area.as_staff(&actor).await?;
    let entries: Vec<QueueEntry> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {ENTRY} FROM review_queue WHERE state = 'pending' AND ($1::uuid IS NULL OR entry_id > $1) \
         ORDER BY entry_id LIMIT $2"
    )))
    .bind(page.after::<Uuid>()?)
    .bind(page.size() + 1)
    .fetch_all(&mut *tx)
    .await?;
    let page = Page::new(entries, page.size(), |entry| entry.entry_id);
    area.logged(
        &actor,
        page.items.iter().map(|entry| entry.author_id).collect(),
        "read a held text",
    )
    .await?;
    Ok(Json(page))
}

/// Decide a queue entry: show the text again, or remove it.
#[utoipa::path(
    post,
    path = "/staff/queue/{entry_id}/decide",
    tag = "moderation",
    params(("entry_id" = Uuid, Path, description = "The queue entry.")),
    request_body = Decision,
    responses((status = 200, body = QueueEntry))
)]
pub(crate) async fn decide(
    State(area): State<Moderation>,
    actor: Actor,
    InPath(entry_id): InPath<Uuid>,
    Body(body): Body<Decision>,
) -> Result<Json<QueueEntry>> {
    let state = match body.decision.as_str() {
        "approve" => "approved",
        "remove" => "removed",
        _ => {
            return Err(Problem::invalid(
                "request.field_malformed",
                "A field is not in the form it must take.",
            )
            .with("field", "decision"));
        }
    };
    let mut tx = area.as_staff(&actor).await?;
    let entry: QueueEntry = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE review_queue SET state = $2, decided_at = now(), decided_by = $3 \
         WHERE entry_id = $1 AND state = 'pending' RETURNING {ENTRY}"
    )))
    .bind(entry_id)
    .bind(state)
    .bind(actor.user.0)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::not_found)?;
    tx.commit().await?;
    area.logged(&actor, vec![entry.author_id], "decided a held text")
        .await?;
    area.settle(
        &entry.kind,
        entry.target_id,
        entry.author_id,
        state == "removed",
    )
    .await?;
    Ok(Json(entry))
}

/// The reports on one thing.
#[utoipa::path(
    get,
    path = "/staff/reports",
    tag = "moderation",
    params(ReportsOf),
    responses((status = 200, body = [ReportView]))
)]
pub(crate) async fn list_reports(
    State(area): State<Moderation>,
    actor: Actor,
    InQuery(of): InQuery<ReportsOf>,
) -> Result<Json<Vec<ReportView>>> {
    let mut tx = area.as_staff(&actor).await?;
    let reports: Vec<ReportView> = sqlx::query_as(
        "SELECT report_id, reporter_id, author_id, reason, text_reported, weight, created_at, upheld \
         FROM reports WHERE kind = $1 AND target_id = $2 ORDER BY report_id",
    )
    .bind(&of.kind)
    .bind(of.target_id)
    .fetch_all(&mut *tx)
    .await?;
    area.logged(
        &actor,
        reports.iter().map(|report| report.author_id).collect(),
        "read reports",
    )
    .await?;
    Ok(Json(reports))
}

const TAKEDOWN: &str = "takedown_id, kind, target_id, author_id, claimant_name, claimant_email, work, statement, \
    received_at, state, counter_notice";

/// The copyright notices that wait for a decision.
#[utoipa::path(get, path = "/staff/takedowns", tag = "moderation", responses((status = 200, body = [TakedownView])))]
pub(crate) async fn list_takedowns(
    State(area): State<Moderation>,
    actor: Actor,
) -> Result<Json<Vec<TakedownView>>> {
    let mut tx = area.as_staff(&actor).await?;
    let notices: Vec<TakedownView> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {TAKEDOWN} FROM takedowns WHERE state IN ('received', 'countered') ORDER BY takedown_id"
    )))
    .fetch_all(&mut *tx)
    .await?;
    area.logged(
        &actor,
        notices
            .iter()
            .filter_map(|notice| notice.author_id)
            .collect(),
        "read a copyright notice",
    )
    .await?;
    Ok(Json(notices))
}

/// Decide a copyright notice: uphold it and remove what it names, or reject it and show
/// that again.
#[utoipa::path(
    post,
    path = "/staff/takedowns/{takedown_id}/decide",
    tag = "moderation",
    params(("takedown_id" = Uuid, Path, description = "The notice.")),
    request_body = TakedownDecision,
    responses((status = 200, body = TakedownView))
)]
pub(crate) async fn decide_takedown(
    State(area): State<Moderation>,
    actor: Actor,
    InPath(takedown_id): InPath<Uuid>,
    Body(body): Body<TakedownDecision>,
) -> Result<Json<TakedownView>> {
    let mut tx = area.as_staff(&actor).await?;
    let notice: TakedownView = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE takedowns SET state = $2, decided_at = now(), decided_by = $3 \
         WHERE takedown_id = $1 AND state IN ('received', 'countered') RETURNING {TAKEDOWN}"
    )))
    .bind(takedown_id)
    .bind(if body.upheld { "upheld" } else { "rejected" })
    .bind(actor.user.0)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::not_found)?;
    sqlx::query(
        "UPDATE review_queue SET state = $3, decided_at = now(), decided_by = $4 \
         WHERE kind = $1 AND target_id = $2 AND state = 'pending'",
    )
    .bind(&notice.kind)
    .bind(notice.target_id)
    .bind(if body.upheld { "removed" } else { "approved" })
    .bind(actor.user.0)
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if let Some(author) = notice.author_id {
        area.logged(&actor, vec![author], "decided a copyright notice")
            .await?;
        area.settle(&notice.kind, notice.target_id, author, body.upheld)
            .await?;
    }
    Ok(Json(notice))
}
