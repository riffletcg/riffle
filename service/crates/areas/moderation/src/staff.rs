//! What staff do: read the review queue, the reports, and the copyright notices, and decide;
//! and hide a handle's results at the request of someone who is not a user.
//! Staff rights need a staff account signed in with a passkey. The reads go through a
//! database role that sees reports, the queue, and notices and nothing else, and each one is
//! written to the access log of the user whose text was read, before it is returned. A
//! decision commits whole, with what it settles, its notice, and its action where the text
//! lives, or not at all.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Body, InPath, InQuery, bounded};
use riffle_service_kernel::{Actor, Problem, Result, Tx, UserId, db};
use riffle_service_notifications::{Notice, kinds, notice};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use crate::{AREA, Act, Moderation};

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
#[derive(Debug, Serialize, Deserialize, ToSchema)]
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

/// A copyright notice, as staff read it: everything the claimant and the author sent.
#[derive(Debug, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct TakedownView {
    pub takedown_id: Uuid,
    pub kind: String,
    pub target_id: Uuid,
    pub author_id: Option<UserId>,
    pub work: String,
    pub claimant_name: String,
    pub claimant_address: String,
    pub claimant_phone: String,
    pub claimant_email: String,
    /// The claimant's typed full name.
    pub signature: String,
    #[serde(with = "time::serde::rfc3339")]
    pub received_at: OffsetDateTime,
    /// `received`, `upheld`, `rejected`, `countered`, `in_court`, or `restored`.
    pub state: String,
    /// When staff upheld the notice, which counts against its author until the text is shown
    /// again.
    #[serde(with = "time::serde::rfc3339::option")]
    pub upheld_at: Option<OffsetDateTime>,
    /// The author's counter-notice: their name, postal address, phone, and typed full name.
    pub counter_name: Option<String>,
    pub counter_address: Option<String>,
    pub counter_phone: Option<String>,
    pub counter_signature: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub countered_at: Option<OffsetDateTime>,
    /// When the counter-notice was sent on to the claimant. Null after a counter-notice while
    /// no mail provider is configured, until staff send it on by hand and mark it.
    #[serde(with = "time::serde::rfc3339::option")]
    pub forwarded_at: Option<OffsetDateTime>,
    /// When the text is shown again, unless the claimant goes to court first.
    #[serde(with = "time::serde::rfc3339::option")]
    pub restore_after: Option<OffsetDateTime>,
    /// When staff marked that the claimant told Riffle they went to court.
    #[serde(with = "time::serde::rfc3339::option")]
    pub court_action_at: Option<OffsetDateTime>,
}

/// A decision on a copyright notice.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TakedownDecision {
    /// True to keep the text hidden, which counts against its author; false to show it again.
    pub upheld: bool,
}

const ENTRY: &str = "entry_id, kind, target_id, author_id, text, reason, score, state, created_at";

const REPORT: &str =
    "report_id, reporter_id, author_id, reason, text_reported, weight, created_at, upheld";

const TAKEDOWN: &str = "takedown_id, kind, target_id, author_id, work, claimant_name, claimant_address, \
    claimant_phone, claimant_email, signature, received_at, state, upheld_at, counter_name, counter_address, \
    counter_phone, counter_signature, countered_at, forwarded_at, restore_after, court_action_at";

impl Moderation {
    /// A transaction as the staff role, acting for the staff member, for a request that has
    /// staff rights.
    async fn as_staff(&self, actor: &Actor) -> Result<Tx> {
        if !actor.is_staff() {
            return Err(Problem::forbidden());
        }
        let mut tx = self.inner.staff.begin().await?;
        db::enter(&mut tx, AREA).await?;
        db::act(&mut tx, actor.user, actor.space).await?;
        Ok(tx)
    }

    /// Write a staff read or decision to the access log of each user it touched, once each.
    async fn logged(&self, staff: UserId, mut subjects: Vec<UserId>, action: &str) -> Result<()> {
        subjects.sort_by_key(|subject| subject.0);
        subjects.dedup();
        for subject in subjects {
            self.inner
                .accounts
                .record_staff_access(staff, subject, action)
                .await?;
        }
        Ok(())
    }

    /// Settle a decision in its own transaction: have the text hidden, shown again, or removed
    /// where it lives, settle the reports on it, and tell its author what was decided. All of
    /// it commits with the decision, or none of it does.
    pub(crate) async fn settle(
        &self,
        tx: &mut PgConnection,
        kind: &str,
        target_id: Uuid,
        author: UserId,
        act: Act,
        decision: &str,
    ) -> Result<()> {
        self.act(tx, kind, target_id, author, act).await?;
        sqlx::query!(
            "UPDATE reports SET resolved_at = now(), upheld = $3 \
             WHERE kind = $1 AND target_id = $2 AND resolved_at IS NULL",
            kind,
            target_id,
            act != Act::Restore
        )
        .execute(&mut *tx)
        .await?;
        let told = Notice {
            kind: &kinds::MODERATED,
            payload: serde_json::json!({ "kind": kind, "target_id": target_id, "decision": decision }),
        };
        notice(tx, author, &told).await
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
        actor.user,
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
    params(
        ("entry_id" = Uuid, Path, description = "The queue entry."),
        riffle_service_idempotency::Key
    ),
    request_body = Decision,
    responses((status = 200, body = QueueEntry))
)]
pub(crate) async fn decide(
    State(area): State<Moderation>,
    actor: Actor,
    key: Key,
    InPath(entry_id): InPath<Uuid>,
    Body(body): Body<Decision>,
) -> Result<Response> {
    let state = match body.decision.as_str() {
        "approve" => "approved",
        "remove" => "removed",
        _ => return Err(Problem::field_malformed("decision")),
    };
    let mut tx = area.as_staff(&actor).await?;
    let (moderation, staff) = (area.clone(), actor.user);
    let decided = once(&mut tx, &actor, &key, body, StatusCode::OK, move |tx, _| {
        Box::pin(async move {
            let entry: QueueEntry = sqlx::query_as(sqlx::AssertSqlSafe(format!(
                "UPDATE review_queue SET state = $2, decided_at = now(), decided_by = $3 \
                 WHERE entry_id = $1 AND state = 'pending' RETURNING {ENTRY}"
            )))
            .bind(entry_id)
            .bind(state)
            .bind(staff.0)
            .fetch_optional(&mut **tx)
            .await?
            .ok_or_else(Problem::not_found)?;
            let act = if state == "removed" {
                Act::Remove
            } else {
                Act::Restore
            };
            moderation
                .settle(
                    tx,
                    &entry.kind,
                    entry.target_id,
                    entry.author_id,
                    act,
                    state,
                )
                .await?;
            moderation
                .logged(staff, vec![entry.author_id], "decided a held text")
                .await?;
            Ok(entry)
        })
    })
    .await?;
    tx.commit().await?;
    Ok(decided)
}

/// The reports on one thing, a page at a time.
#[utoipa::path(
    get,
    path = "/staff/reports",
    tag = "moderation",
    params(ReportsOf, PageRequest),
    responses((status = 200, body = Page<ReportView>))
)]
pub(crate) async fn list_reports(
    State(area): State<Moderation>,
    actor: Actor,
    InQuery(of): InQuery<ReportsOf>,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<ReportView>>> {
    let mut tx = area.as_staff(&actor).await?;
    let reports: Vec<ReportView> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {REPORT} FROM reports WHERE kind = $1 AND target_id = $2 \
         AND ($3::uuid IS NULL OR report_id > $3) ORDER BY report_id LIMIT $4"
    )))
    .bind(&of.kind)
    .bind(of.target_id)
    .bind(page.after::<Uuid>()?)
    .bind(page.size() + 1)
    .fetch_all(&mut *tx)
    .await?;
    let page = Page::new(reports, page.size(), |report| report.report_id);
    area.logged(
        actor.user,
        page.items.iter().map(|report| report.author_id).collect(),
        "read reports",
    )
    .await?;
    Ok(Json(page))
}

/// The copyright notices that wait for staff, oldest first, a page at a time: those not yet
/// decided, those countered and waiting for the day the text is shown again, and those whose
/// claimant went to court.
#[utoipa::path(
    get,
    path = "/staff/takedowns",
    tag = "moderation",
    params(PageRequest),
    responses((status = 200, body = Page<TakedownView>))
)]
pub(crate) async fn list_takedowns(
    State(area): State<Moderation>,
    actor: Actor,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<TakedownView>>> {
    let mut tx = area.as_staff(&actor).await?;
    let notices: Vec<TakedownView> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {TAKEDOWN} FROM takedowns WHERE state IN ('received', 'countered', 'in_court') \
         AND ($1::uuid IS NULL OR takedown_id > $1) ORDER BY takedown_id LIMIT $2"
    )))
    .bind(page.after::<Uuid>()?)
    .bind(page.size() + 1)
    .fetch_all(&mut *tx)
    .await?;
    let page = Page::new(notices, page.size(), |notice| notice.takedown_id);
    area.logged(
        actor.user,
        page.items
            .iter()
            .filter_map(|notice| notice.author_id)
            .collect(),
        "read a copyright notice",
    )
    .await?;
    Ok(Json(page))
}

/// Decide a copyright notice. Upheld, the text stays hidden and the notice counts against its
/// author; a countered notice still shows the text again on its day unless the claimant goes
/// to court. Rejected, the text is shown again at once.
#[utoipa::path(
    post,
    path = "/staff/takedowns/{takedown_id}/decide",
    tag = "moderation",
    params(
        ("takedown_id" = Uuid, Path, description = "The notice."),
        riffle_service_idempotency::Key
    ),
    request_body = TakedownDecision,
    responses((status = 200, body = TakedownView))
)]
pub(crate) async fn decide_takedown(
    State(area): State<Moderation>,
    actor: Actor,
    key: Key,
    InPath(takedown_id): InPath<Uuid>,
    Body(body): Body<TakedownDecision>,
) -> Result<Response> {
    let mut tx = area.as_staff(&actor).await?;
    let (moderation, staff) = (area.clone(), actor.user);
    let decided = once(
        &mut tx,
        &actor,
        &key,
        body,
        StatusCode::OK,
        move |tx, body| {
            Box::pin(async move {
                let notice: TakedownView = sqlx::query_as(sqlx::AssertSqlSafe(format!(
                    "UPDATE takedowns SET \
                         state = CASE WHEN NOT $2 THEN 'rejected' WHEN state = 'received' THEN 'upheld' ELSE state END, \
                         upheld_at = CASE WHEN $2 THEN now() END, restore_after = CASE WHEN $2 THEN restore_after END, \
                         decided_at = now(), decided_by = $3 \
                     WHERE takedown_id = $1 AND CASE WHEN $2 \
                         THEN upheld_at IS NULL AND state IN ('received', 'countered', 'in_court') \
                         ELSE state IN ('received', 'upheld', 'countered', 'in_court') END \
                     RETURNING {TAKEDOWN}"
                )))
                .bind(takedown_id)
                .bind(body.upheld)
                .bind(staff.0)
                .fetch_optional(&mut **tx)
                .await?
                .ok_or_else(Problem::not_found)?;
                let (act, decision) = if body.upheld {
                    (Act::Hide, "hidden")
                } else {
                    (Act::Restore, "approved")
                };
                sqlx::query(
                    "UPDATE review_queue SET state = $3, decided_at = now(), decided_by = $4 \
                     WHERE kind = $1 AND target_id = $2 AND reason = 'takedown' AND state <> $3",
                )
                .bind(&notice.kind)
                .bind(notice.target_id)
                .bind(if body.upheld { "removed" } else { "approved" })
                .bind(staff.0)
                .execute(&mut **tx)
                .await?;
                if let Some(author) = notice.author_id {
                    moderation
                        .settle(tx, &notice.kind, notice.target_id, author, act, decision)
                        .await?;
                    moderation
                        .logged(staff, vec![author], "decided a copyright notice")
                        .await?;
                }
                Ok(notice)
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(decided)
}

/// Mark that a countered notice's claimant told Riffle they filed an action seeking a court
/// order against the author, before the day the text was to be shown again. The text stays
/// hidden, and its author is told.
#[utoipa::path(
    post,
    path = "/staff/takedowns/{takedown_id}/court-action",
    tag = "moderation",
    params(("takedown_id" = Uuid, Path, description = "The notice.")),
    responses((status = 200, body = TakedownView))
)]
pub(crate) async fn mark_court_action(
    State(area): State<Moderation>,
    actor: Actor,
    InPath(takedown_id): InPath<Uuid>,
) -> Result<Json<TakedownView>> {
    let mut tx = area.as_staff(&actor).await?;
    let takedown: TakedownView = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE takedowns SET state = 'in_court', court_action_at = now(), restore_after = NULL \
         WHERE takedown_id = $1 AND state = 'countered' RETURNING {TAKEDOWN}"
    )))
    .bind(takedown_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::not_found)?;
    if let Some(author) = takedown.author_id {
        let told = Notice {
            kind: &kinds::COPYRIGHT_COURT,
            payload: serde_json::json!({
                "takedown_id": takedown_id, "kind": takedown.kind, "target_id": takedown.target_id,
            }),
        };
        notice(&mut tx, author, &told).await?;
        area.logged(actor.user, vec![author], "marked a court action")
            .await?;
    }
    tx.commit().await?;
    Ok(Json(takedown))
}

/// Mark a counter-notice sent on to its claimant by hand, which staff do while no mail
/// provider is configured.
#[utoipa::path(
    post,
    path = "/staff/takedowns/{takedown_id}/forwarded",
    tag = "moderation",
    params(("takedown_id" = Uuid, Path, description = "The notice.")),
    responses((status = 200, body = TakedownView))
)]
pub(crate) async fn mark_forwarded(
    State(area): State<Moderation>,
    actor: Actor,
    InPath(takedown_id): InPath<Uuid>,
) -> Result<Json<TakedownView>> {
    let mut tx = area.as_staff(&actor).await?;
    let notice: TakedownView = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE takedowns SET forwarded_at = now() \
         WHERE takedown_id = $1 AND countered_at IS NOT NULL AND forwarded_at IS NULL RETURNING {TAKEDOWN}"
    )))
    .bind(takedown_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::not_found)?;
    tx.commit().await?;
    tracing::info!(target: "riffle::staff", staff = %actor.user, %takedown_id, "sent a counter-notice on");
    Ok(Json(notice))
}

/// The most letters a handle has.
const HANDLE_MOST: usize = 100;

/// Hide a handle's results everywhere Riffle shows them, at the request of someone who is not
/// a user. It takes effect at once, and the next release that names players leaves the
/// handle out.
#[utoipa::path(
    post,
    path = "/staff/handles/{handle}/hide",
    tag = "moderation",
    params(("handle" = String, Path, description = "The handle, as its source shows it.")),
    responses((status = 204))
)]
pub(crate) async fn hide_handle(
    State(area): State<Moderation>,
    actor: Actor,
    InPath(handle): InPath<String>,
) -> Result<StatusCode> {
    let handle = bounded("handle", &handle, HANDLE_MOST)?;
    let mut tx = area.as_staff(&actor).await?;
    sqlx::query!(
        "INSERT INTO hidden_handles (handle) VALUES ($1) ON CONFLICT DO NOTHING",
        handle
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    tracing::info!(target: "riffle::staff", staff = %actor.user, handle, "hid a handle");
    Ok(StatusCode::NO_CONTENT)
}
