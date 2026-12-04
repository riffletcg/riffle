//! The moderation area: keeping what users show each other fit to be shown, mostly without
//! a person.
//!
//! An area that stores text other people see calls [`Moderation::check`] before it shows
//! the text, and implements the kernel's `Moderated` so a decision made here can hide,
//! restore, or remove it there. Moderation reads only what is shown: private data is never
//! shown to anyone, and the service cannot read it.

#![forbid(unsafe_code)]

mod staff;
pub mod trust;

use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use riffle_service_accounts::Accounts;
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::request::{Body, Client, InPath};
use riffle_service_kernel::{
    Actor, Database, Moderated, Problem, Result, Shown, TrustLevel, UserData, UserId, Wired, db,
    problem,
};
use riffle_service_limits::{Limit, Limiter, address_subject};
use riffle_service_notifications::Notifications;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use time::OffsetDateTime;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

pub use staff::{Decision, QueueEntry, ReportView, TakedownDecision, TakedownView};
pub use trust::{Classifier, NoClassifier, Settings};

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "moderation";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// Copyright notices from one address, which needs no account to send one.
const NOTICES_PER_ADDRESS: Limit = Limit {
    name: "takedowns",
    requests: 5,
    window: std::time::Duration::from_secs(3600),
};

/// What the check concluded about a text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// The text may be shown.
    Shown,
    /// The text waits for a person to look at it, and is not shown until then.
    Held,
}

/// The moderation area, as the binary and the other areas hold it.
#[derive(Clone)]
pub struct Moderation {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    staff: Database,
    settings: Settings,
    accounts: Accounts,
    notifications: Notifications,
    classifier: Arc<dyn Classifier>,
    limiter: Limiter,
    moderated: Wired<dyn Moderated>,
}

impl Moderation {
    /// The area over a database.
    pub fn new(
        database: &DatabaseSettings,
        settings: Settings,
        accounts: Accounts,
        notifications: Notifications,
        classifier: Arc<dyn Classifier>,
    ) -> std::result::Result<Self, String> {
        let connect = |role: &str| {
            Database::connect(database, role).map_err(|error| format!("{role}: {error}"))
        };
        let db = connect(&db::runtime_role(AREA))?;
        Ok(Self {
            inner: Arc::new(Inner {
                limiter: Limiter::new(riffle_service_limits::Postgres(db.clone())),
                db,
                staff: connect(db::STAFF)?,
                settings,
                accounts,
                notifications,
                classifier,
                moderated: Wired::new(),
            }),
        })
    }

    /// Hand the area every area's shown text. The binary calls this once, when every area
    /// exists.
    pub fn wire_moderated(&self, areas: &[Arc<dyn Moderated>]) {
        self.inner.moderated.set(areas);
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        self.inner.limiter.clone()
    }

    /// The area's routes, to be served under `/v1/moderation`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(report))
            .routes(routes!(list_blocks))
            .routes(routes!(block, unblock))
            .routes(routes!(file_takedown))
            .routes(routes!(counter_takedown))
            .routes(routes!(staff::list_queue))
            .routes(routes!(staff::decide))
            .routes(routes!(staff::list_reports))
            .routes(routes!(staff::list_takedowns))
            .routes(routes!(staff::decide_takedown))
            .with_state(self.clone())
    }

    /// The area that holds a kind of shown text.
    fn holder(&self, kind: &str) -> Result<Arc<dyn Moderated>> {
        self.inner
            .moderated
            .get()
            .into_iter()
            .find(|area| area.kinds().contains(&kind))
            .ok_or_else(|| {
                Problem::invalid(
                    "moderation.kind_unknown",
                    "There is no such kind of thing to moderate.",
                )
            })
    }

    async fn shown(&self, kind: &str, id: Uuid) -> Result<Shown> {
        self.holder(kind)?
            .shown(kind, id)
            .await?
            .ok_or_else(Problem::not_found)
    }

    /// Check a text before it is shown. A link from an account too new to post one is
    /// refused outright; a text the check distrusts is held, and joins the review queue.
    pub async fn check(
        &self,
        author: UserId,
        kind: &'static str,
        id: Uuid,
        text: &str,
    ) -> Result<Verdict> {
        let settings = &self.inner.settings;
        let level = self.refresh_trust(author).await?;
        if level < settings.links_from && trust::has_link(text) {
            return Err(Problem::invalid(
                "moderation.links_not_allowed",
                "A new account cannot post links.",
            ));
        }
        let mut tx = self.inner.db.begin().await?;
        let (reason, score) = if settings.has_held_word(text) {
            (Some("check"), None)
        } else if level == TrustLevel::NEW
            && self.checked_texts(&mut tx, author).await? < settings.checked_first_texts
        {
            let score = self.inner.classifier.score(text).await;
            (
                (score >= settings.hold_from_score).then_some("check"),
                Some(score),
            )
        } else {
            return Ok(Verdict::Shown);
        };
        // One of a new account's first texts is written down even when it passes: the
        // count of them is what ends the classifier's attention.
        let held = reason.is_some();
        sqlx::query!(
            "INSERT INTO review_queue (entry_id, kind, target_id, author_id, text, reason, score, state, decided_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, CASE WHEN $8 = 'approved' THEN now() END)",
            Uuid::now_v7(),
            kind,
            id,
            author.0,
            text,
            reason.unwrap_or("first_texts"),
            score,
            if held { "pending" } else { "approved" }
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(if held { Verdict::Held } else { Verdict::Shown })
    }

    async fn checked_texts(&self, tx: &mut PgConnection, author: UserId) -> Result<i64> {
        Ok(sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM review_queue WHERE author_id = $1 AND state = 'approved'"#,
            author.0
        )
        .fetch_one(tx)
        .await?)
    }

    /// Work out an account's trust level from its age and its history, and record it on the
    /// account when it has changed.
    pub async fn refresh_trust(&self, user: UserId) -> Result<TrustLevel> {
        let account = self
            .inner
            .accounts
            .account(user)
            .await?
            .ok_or_else(Problem::not_found)?;
        let settings = &self.inner.settings;
        let removed = sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM review_queue
               WHERE author_id = $1 AND state = 'removed' AND decided_at > now() - make_interval(secs => $2)"#,
            user.0,
            settings.removed_counts_for.as_seconds_f64()
        )
        .fetch_one(self.inner.db.pool())
        .await?;
        let level = settings.level_for(OffsetDateTime::now_utc() - account.created_at, removed);
        if level != account.trust_level {
            self.inner.accounts.set_trust_level(user, level).await?;
        }
        Ok(level)
    }

    /// Whether a short text shown only inside a group, such as its name, has a held word.
    pub fn holds_word(&self, text: &str) -> bool {
        self.inner.settings.has_held_word(text)
    }

    /// Whether a viewer has blocked an author, whose text is then not shown to them.
    pub async fn has_blocked(&self, viewer: UserId, author: UserId) -> Result<bool> {
        let mut tx = self.inner.db.acting(viewer, viewer.into()).await?;
        Ok(sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT FROM blocks WHERE blocker_id = $1 AND blocked_id = $2) AS "blocked!""#,
            viewer.0,
            author.0
        )
        .fetch_one(&mut *tx)
        .await?)
    }

    /// Everyone a viewer has blocked.
    pub async fn blocked_by(&self, viewer: UserId) -> Result<Vec<UserId>> {
        let mut tx = self.inner.db.acting(viewer, viewer.into()).await?;
        let blocked = sqlx::query_scalar!(
            "SELECT blocked_id FROM blocks WHERE blocker_id = $1",
            viewer.0
        )
        .fetch_all(&mut *tx)
        .await?;
        Ok(blocked.into_iter().map(UserId).collect())
    }

    /// Put a text before a person: stop showing it and add it to the queue, unless it is
    /// waiting there already.
    async fn hold(&self, kind: &str, id: Uuid, shown: &Shown, reason: &str) -> Result<()> {
        let mut tx = self.inner.db.begin().await?;
        let waiting = sqlx::query_scalar!(
            r#"SELECT EXISTS (SELECT FROM review_queue WHERE kind = $1 AND target_id = $2 AND state = 'pending')
               AS "waiting!""#,
            kind,
            id
        )
        .fetch_one(&mut *tx)
        .await?;
        if !waiting {
            sqlx::query!(
                "INSERT INTO review_queue (entry_id, kind, target_id, author_id, text, reason) \
                 VALUES ($1, $2, $3, $4, $5, $6)",
                Uuid::now_v7(),
                kind,
                id,
                shown.author.0,
                shown.text,
                reason
            )
            .execute(&mut *tx)
            .await?;
            tx.commit().await?;
            self.holder(kind)?.hide(kind, id).await?;
        }
        Ok(())
    }
}

/// A report of something shown.
#[derive(Debug, Deserialize, ToSchema)]
pub struct NewReport {
    /// The kind of thing, such as `social.comment`.
    pub kind: String,
    pub target_id: Uuid,
    /// `spam`, `abuse`, `illegal`, or `other`.
    pub reason: String,
}

/// Report something shown. Reports are weighted by the reporter's trust level, and enough
/// weight hides the text until a person has looked.
#[utoipa::path(post, path = "/reports", tag = "moderation", request_body = NewReport, responses((status = 202)))]
async fn report(
    State(area): State<Moderation>,
    actor: Actor,
    Body(body): Body<NewReport>,
) -> Result<StatusCode> {
    if !matches!(body.reason.as_str(), "spam" | "abuse" | "illegal" | "other") {
        return Err(Problem::invalid(
            "request.field_malformed",
            "A field is not in the form it must take.",
        )
        .with("field", "reason"));
    }
    let shown = area.shown(&body.kind, body.target_id).await?;
    if shown.author == actor.user {
        return Err(Problem::invalid("moderation.own_text", "This is your own."));
    }
    let settings = &area.inner.settings;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let reported = sqlx::query!(
        "INSERT INTO reports (report_id, reporter_id, kind, target_id, author_id, reason, text_reported, weight) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        Uuid::now_v7(),
        actor.user.0,
        body.kind,
        body.target_id,
        shown.author.0,
        body.reason,
        shown.text,
        settings.report_weight(actor.trust)
    )
    .execute(&mut *tx)
    .await;
    if reported.as_ref().is_err_and(problem::is_unique_violation) {
        return Err(Problem::conflict(
            "moderation.reported",
            "You have reported this already.",
        ));
    }
    reported?;
    tx.commit().await?;

    let weight = sqlx::query_scalar!(
        r#"SELECT coalesce(sum(weight), 0) AS "weight!" FROM reports
           WHERE kind = $1 AND target_id = $2 AND resolved_at IS NULL"#,
        body.kind,
        body.target_id
    )
    .fetch_one(area.inner.db.pool())
    .await?;
    if weight >= settings.hide_at_weight {
        area.hold(&body.kind, body.target_id, &shown, "reports")
            .await?;
    }
    Ok(StatusCode::ACCEPTED)
}

/// Everyone the user has blocked.
#[utoipa::path(get, path = "/blocks", tag = "moderation", responses((status = 200, body = [UserId])))]
async fn list_blocks(State(area): State<Moderation>, actor: Actor) -> Result<Json<Vec<UserId>>> {
    Ok(Json(area.blocked_by(actor.user).await?))
}

/// Block a user: nothing they write is shown to the one who blocked them.
#[utoipa::path(
    put,
    path = "/blocks/{user_id}",
    tag = "moderation",
    params(("user_id" = UserId, Path, description = "The user to block.")),
    responses((status = 204))
)]
async fn block(
    State(area): State<Moderation>,
    actor: Actor,
    InPath(blocked): InPath<UserId>,
) -> Result<StatusCode> {
    if blocked == actor.user {
        return Err(Problem::invalid("moderation.own_text", "This is your own."));
    }
    let mut tx = area.inner.db.acting_as(&actor).await?;
    sqlx::query!(
        "INSERT INTO blocks (blocker_id, blocked_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
        actor.user.0,
        blocked.0
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Stop blocking a user.
#[utoipa::path(
    delete,
    path = "/blocks/{user_id}",
    tag = "moderation",
    params(("user_id" = UserId, Path, description = "The user to stop blocking.")),
    responses((status = 204))
)]
async fn unblock(
    State(area): State<Moderation>,
    actor: Actor,
    InPath(blocked): InPath<UserId>,
) -> Result<StatusCode> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    sqlx::query!(
        "DELETE FROM blocks WHERE blocker_id = $1 AND blocked_id = $2",
        actor.user.0,
        blocked.0
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// A copyright notice about something shown.
#[derive(Debug, Deserialize, ToSchema)]
pub struct NewTakedown {
    pub kind: String,
    pub target_id: Uuid,
    pub claimant_name: String,
    pub claimant_email: String,
    /// The work the claimant says is theirs.
    pub work: String,
    /// The claimant's statement, in their own words.
    pub statement: String,
}

/// What a claimant is told: the notice's id, for any letter that follows.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TakedownReceived {
    pub takedown_id: Uuid,
}

/// A counter-notice from the author of what a notice was about.
#[derive(Debug, Deserialize, ToSchema)]
pub struct CounterNotice {
    pub statement: String,
}

fn stated(field: &str, value: &str, most: usize) -> Result<()> {
    if value.trim().is_empty() || value.len() > most {
        return Err(Problem::invalid(
            "request.field_malformed",
            "A field is not in the form it must take.",
        )
        .with("field", field));
    }
    Ok(())
}

/// Send a copyright notice. It needs no account. The thing it names goes before a person,
/// and the notice is kept as it was received.
#[utoipa::path(
    post,
    path = "/takedowns",
    tag = "moderation",
    request_body = NewTakedown,
    responses((status = 202, body = TakedownReceived))
)]
async fn file_takedown(
    State(area): State<Moderation>,
    client: Client,
    Body(body): Body<NewTakedown>,
) -> Result<Response> {
    area.inner
        .limiter
        .check(&NOTICES_PER_ADDRESS, &address_subject(&client))
        .await?;
    stated("claimant_name", &body.claimant_name, 200)?;
    stated("work", &body.work, 2000)?;
    stated("statement", &body.statement, 10_000)?;
    if !body.claimant_email.contains('@') {
        stated("claimant_email", "", 0)?;
    }
    let shown = area.shown(&body.kind, body.target_id).await?;
    let takedown_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO takedowns (takedown_id, kind, target_id, author_id, claimant_name, claimant_email, work, \
             statement) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        takedown_id,
        body.kind,
        body.target_id,
        shown.author.0,
        body.claimant_name.trim(),
        body.claimant_email.trim(),
        body.work,
        body.statement
    )
    .execute(area.inner.db.pool())
    .await?;
    area.hold(&body.kind, body.target_id, &shown, "takedown")
        .await?;
    Ok((StatusCode::ACCEPTED, Json(TakedownReceived { takedown_id })).into_response())
}

/// Answer a copyright notice about one's own text with a counter-notice.
#[utoipa::path(
    post,
    path = "/takedowns/{takedown_id}/counter-notice",
    tag = "moderation",
    params(("takedown_id" = Uuid, Path, description = "The notice.")),
    request_body = CounterNotice,
    responses((status = 202))
)]
async fn counter_takedown(
    State(area): State<Moderation>,
    actor: Actor,
    InPath(takedown_id): InPath<Uuid>,
    Body(body): Body<CounterNotice>,
) -> Result<StatusCode> {
    stated("statement", &body.statement, 10_000)?;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let countered = sqlx::query!(
        "UPDATE takedowns SET counter_notice = $2, state = 'countered' \
         WHERE takedown_id = $1 AND counter_notice IS NULL",
        takedown_id,
        body.statement
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    if countered.rows_affected() == 0 {
        Err(Problem::not_found())
    } else {
        Ok(StatusCode::ACCEPTED)
    }
}

#[async_trait]
impl UserData for Moderation {
    fn area(&self) -> &'static str {
        AREA
    }

    async fn export(&self, user: UserId) -> Result<Value> {
        let mut tx = self.inner.db.acting(user, user.into()).await?;
        let exported = sqlx::query_scalar!(
            r#"SELECT jsonb_build_object(
                'blocks', (SELECT coalesce(jsonb_agg(jsonb_build_object('blocked_id', blocked_id,
                        'created_at', created_at)), '[]')
                    FROM blocks WHERE blocker_id = $1),
                'reports', (SELECT coalesce(jsonb_agg(jsonb_build_object('kind', kind, 'target_id', target_id,
                        'reason', reason, 'created_at', created_at, 'resolved_at', resolved_at,
                        'upheld', upheld)), '[]')
                    FROM reports WHERE reporter_id = $1),
                'takedowns', (SELECT coalesce(jsonb_agg(jsonb_build_object('kind', kind, 'target_id', target_id,
                        'work', work, 'received_at', received_at, 'state', state,
                        'counter_notice', counter_notice)), '[]')
                    FROM takedowns WHERE author_id = $1)
            ) AS "exported!""#,
            user.0
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    /// The user's blocks, the queue's copies of their text, and reports about them go. A
    /// report they made stands without their name, and a copyright notice about their text
    /// stays as the claimant's record, without theirs.
    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        for statement in [
            "DELETE FROM blocks WHERE $1 IN (blocker_id, blocked_id)",
            "DELETE FROM reports WHERE author_id = $1",
            "UPDATE reports SET reporter_id = NULL WHERE reporter_id = $1",
            "DELETE FROM review_queue WHERE author_id = $1",
            "UPDATE takedowns SET author_id = NULL, counter_notice = NULL WHERE author_id = $1",
        ] {
            sqlx::query(statement)
                .bind(user.0)
                .execute(&mut *erasure)
                .await?;
        }
        Ok(())
    }
}
