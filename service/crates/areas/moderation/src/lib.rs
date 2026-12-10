//! The moderation area: keeping what users show each other fit to be shown, mostly without
//! a person.
//!
//! An area that stores text other people see passes it through [`Moderation::gate`] in the
//! transaction that writes it, and implements the kernel's `Moderated` so a decision made here
//! can hide, restore, or remove it there. What the check writes down travels in the calling
//! area's outbox, so a write that fails leaves nothing behind. What a decision does where the
//! text lives travels in this area's outbox, so it is carried out once the decision commits,
//! and never if it rolls back. Moderation reads only what is shown: private data is never
//! shown to anyone, and the service cannot read it.

#![forbid(unsafe_code)]

mod notices;
mod staff;
pub mod trust;

use std::sync::Arc;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::Response;
use riffle_service_accounts::Accounts;
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::db::Settings as DatabaseSettings;
use riffle_service_kernel::page::{Page, PageRequest};
use riffle_service_kernel::request::{Body, InPath, InQuery};
use riffle_service_kernel::{
    Actor, Database, Moderated, Problem, Result, Shown, TrustLevel, UserData, UserId, Wired, db,
    problem,
};
use riffle_service_limits::{Limit, Limiter};
use riffle_service_mail::Mailer;
use riffle_service_outbox::{Consumer, Event as Relayed, publish};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sqlx::PgConnection;
use sqlx::migrate::Migrator;
use time::{Duration, OffsetDateTime};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

pub use notices::{
    AuthorTakedown, CounterNotice, NewTakedown, RESTORED_AFTER_WEEKDAYS, TakedownReceived,
    restoration,
};
pub use staff::{Decision, QueueEntry, ReportView, TakedownDecision, TakedownView};
pub use trust::{Classifier, LEGAL_EMAIL, NoClassifier, Settings};

/// The area's name, its schema's, and the last part of its path prefix.
pub const AREA: &str = "moderation";

/// The area's migrations, run as its migration role.
pub static MIGRATIONS: Migrator = sqlx::migrate!("./migrations");

/// How long a text may wait for a person: a person decides within seven days, the one
/// response time Riffle promises everywhere. The alert on [`Moderation::oldest_waiting`]
/// fires past it, and anyone may read how long the oldest held text has waited.
pub const QUEUE_OBJECTIVE: Duration = Duration::days(7);

/// Copyright notices from one address, which needs no account to send one.
pub(crate) const NOTICES_PER_ADDRESS: Limit = Limit {
    name: "takedowns",
    requests: 5,
    window: std::time::Duration::from_secs(3600),
};

/// The kind of event that carries what the check wrote down, from the area that wrote the text.
const CHECKED: &str = "moderation.checked";

/// The kind of event that carries an action to the area that shows the text.
const ACTION: &str = "moderation.action";

/// Whether a text is shown to others, or held until a person has looked at it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Visibility {
    /// The text may be shown.
    Shown,
    /// The text waits for a person to look at it, and is not shown until then.
    Held,
}

impl Visibility {
    /// The word an area stores for it: `shown` or `held`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shown => "shown",
            Self::Held => "held",
        }
    }
}

/// What the check writes down about a text: a held text, which joins the review queue, or one
/// of a new account's first texts, which passed and counts toward the texts the classifier
/// reads.
#[derive(Debug, Serialize, Deserialize)]
struct Checked {
    kind: String,
    target_id: Uuid,
    author_id: UserId,
    text: String,
    score: Option<f32>,
    held: bool,
}

impl Checked {
    /// Write it into the review queue, once for its entry.
    async fn record(
        &self,
        tx: &mut PgConnection,
        entry_id: Uuid,
        at: OffsetDateTime,
    ) -> Result<()> {
        // A held text waits for a person; one that passed was decided by the check itself.
        let (reason, state, decided_at) = if self.held {
            ("check", "pending", None)
        } else {
            ("first_texts", "approved", Some(at))
        };
        sqlx::query!(
            "INSERT INTO review_queue (entry_id, kind, target_id, author_id, text, reason, score, state, \
                 created_at, decided_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10) \
             ON CONFLICT (entry_id) DO NOTHING",
            entry_id,
            self.kind,
            self.target_id,
            self.author_id.0,
            self.text,
            reason,
            self.score,
            state,
            at,
            decided_at
        )
        .execute(tx)
        .await?;
        Ok(())
    }
}

/// What the area that shows a text is to do with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Act {
    Hide,
    Restore,
    Remove,
}

/// An action on one shown text, as it travels in the outbox.
#[derive(Debug, Serialize, Deserialize)]
struct Action {
    kind: String,
    target_id: Uuid,
    act: Act,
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
    classifier: Arc<dyn Classifier>,
    mailer: Arc<dyn Mailer>,
    limiter: Limiter,
    moderated: Wired<dyn Moderated>,
}

impl Moderation {
    /// The area over a database, with what scores a text for the automatic check and what
    /// sends a counter-notice on to its claimant.
    pub fn new(
        database: &DatabaseSettings,
        settings: Settings,
        accounts: Accounts,
        classifier: Arc<dyn Classifier>,
        mailer: Arc<dyn Mailer>,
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
                classifier,
                mailer,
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
            .routes(routes!(read_wait))
            .routes(routes!(list_blocks))
            .routes(routes!(block, unblock))
            .routes(routes!(notices::file_takedown))
            .routes(routes!(notices::read_takedown))
            .routes(routes!(notices::counter_takedown))
            .routes(routes!(staff::list_queue))
            .routes(routes!(staff::decide))
            .routes(routes!(staff::list_reports))
            .routes(routes!(staff::list_takedowns))
            .routes(routes!(staff::decide_takedown))
            .routes(routes!(staff::mark_court_action))
            .routes(routes!(staff::mark_forwarded))
            .routes(routes!(staff::hide_handle))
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

    /// Check a text in the transaction that writes it, and say whether to show it or hold it
    /// for a person.
    ///
    /// A text from an author whose upheld copyright notices ended their posting is refused,
    /// as is a link from an account too new to post one; a text the check
    /// distrusts is held, and joins the review queue. What the check writes down goes into
    /// the outbox of the area whose transaction this is, so it counts only if the write
    /// commits: a write refused after the check leaves no queue entry, and does not use up
    /// one of a new account's checked texts.
    pub async fn gate(
        &self,
        tx: &mut PgConnection,
        author: UserId,
        kind: &str,
        id: Uuid,
        text: &str,
    ) -> Result<Visibility> {
        let (visibility, checked) = self.judge(author, kind, id, text).await?;
        if let Some(checked) = checked {
            publish(tx, CHECKED, Some(author), &checked).await?;
        }
        Ok(visibility)
    }

    /// Check a text, and say whether it is shown and what the check writes down about it.
    /// One of a new account's first texts is written down even when it passes: the count of
    /// them is what ends the classifier's attention.
    async fn judge(
        &self,
        author: UserId,
        kind: &str,
        id: Uuid,
        text: &str,
    ) -> Result<(Visibility, Option<Checked>)> {
        let settings = &self.inner.settings;
        if self.upheld_notices(author).await? >= settings.upheld_notices_end_posting {
            return Err(notices::posting_ended());
        }
        let level = self.refresh_trust(author).await?;
        if level < settings.links_from && trust::has_link(text) {
            return Err(Problem::invalid(
                "moderation.links_not_allowed",
                "A new account cannot post links.",
            ));
        }
        let (held, score) = if settings.has_held_word(text) {
            (true, None)
        } else if level == TrustLevel::NEW
            && self.checked_texts(author).await? < settings.checked_first_texts
        {
            let score = self.inner.classifier.score(text).await;
            (score >= settings.hold_from_score, Some(score))
        } else {
            return Ok((Visibility::Shown, None));
        };
        let checked = Checked {
            kind: kind.to_owned(),
            target_id: id,
            author_id: author,
            text: text.to_owned(),
            score,
            held,
        };
        let visibility = if held {
            Visibility::Held
        } else {
            Visibility::Shown
        };
        Ok((visibility, Some(checked)))
    }

    async fn checked_texts(&self, author: UserId) -> Result<i64> {
        Ok(sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM review_queue WHERE author_id = $1 AND state = 'approved'"#,
            author.0
        )
        .fetch_one(self.inner.db.pool())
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

    /// How long the oldest text waiting for a person has waited, or nothing when none waits.
    /// ADR 0030 makes it a metric, with an alert past [`QUEUE_OBJECTIVE`].
    pub async fn oldest_waiting(&self) -> Result<Option<Duration>> {
        let oldest =
            sqlx::query_scalar!("SELECT min(created_at) FROM review_queue WHERE state = 'pending'")
                .fetch_one(self.inner.db.pool())
                .await?;
        Ok(oldest.map(|created| OffsetDateTime::now_utc() - created))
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

    /// Whether an author's text and content is kept from a viewer, or from someone signed
    /// out: the viewer blocked them, or staff closed their account.
    pub async fn hides(&self, viewer: Option<UserId>, author: UserId) -> Result<bool> {
        Ok(self.hidden_from(viewer).await?.contains(&author.0))
    }

    /// The ids of everyone whose text and content a query of what a viewer reads leaves out:
    /// those the viewer blocked, and every account staff closed but the viewer's own. For
    /// someone signed out, the closed accounts.
    pub async fn hidden_from(&self, viewer: Option<UserId>) -> Result<Vec<Uuid>> {
        let mut hidden: Vec<Uuid> = self
            .inner
            .accounts
            .closed()
            .await?
            .into_iter()
            .filter(|closed| Some(*closed) != viewer)
            .map(|closed| closed.0)
            .collect();
        if let Some(viewer) = viewer {
            let mut tx = self.inner.db.acting(viewer, viewer.into()).await?;
            hidden.extend(
                sqlx::query_scalar!(
                    "SELECT blocked_id FROM blocks WHERE blocker_id = $1",
                    viewer.0
                )
                .fetch_all(&mut *tx)
                .await?,
            );
        }
        Ok(hidden)
    }

    /// The handles staff hid at the request of someone who is not a user, which nothing
    /// shows.
    pub async fn hidden_handles(&self) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar!("SELECT handle FROM hidden_handles")
            .fetch_all(self.inner.db.pool())
            .await?)
    }

    /// Have the area that shows a text hide, restore, or remove it once this transaction
    /// commits. A kind no area holds is refused before anything commits.
    async fn act(
        &self,
        tx: &mut PgConnection,
        kind: &str,
        id: Uuid,
        author: UserId,
        act: Act,
    ) -> Result<()> {
        self.holder(kind)?;
        let action = Action {
            kind: kind.to_owned(),
            target_id: id,
            act,
        };
        Ok(publish(tx, ACTION, Some(author), &action).await?)
    }

    /// Put a text before a person: add it to the queue and stop showing it, unless it is
    /// waiting there already. The transaction is the area's own, acting for nobody.
    async fn hold(
        &self,
        tx: &mut PgConnection,
        kind: &str,
        id: Uuid,
        shown: &Shown,
        reason: &str,
    ) -> Result<()> {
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
            self.act(tx, kind, id, shown.author, Act::Hide).await?;
        }
        Ok(())
    }
}

/// How long the review queue keeps people waiting, which the content policy shows.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct QueueWait {
    /// How many seconds the oldest text waiting for a person has waited; none when none waits.
    pub oldest_seconds: Option<i64>,
    /// How many seconds a person takes at most to decide, as Riffle promises.
    pub objective_seconds: i64,
}

/// How long the oldest text held for a person has waited, and how long Riffle promises a
/// decision takes. It names no text and no one, so anyone may read it.
#[utoipa::path(
    get,
    path = "/wait",
    tag = "moderation",
    responses((status = 200, body = QueueWait))
)]
async fn read_wait(State(area): State<Moderation>) -> Result<Json<QueueWait>> {
    let oldest = area.oldest_waiting().await?;
    Ok(Json(QueueWait {
        oldest_seconds: oldest.map(|waited| waited.whole_seconds()),
        objective_seconds: QUEUE_OBJECTIVE.whole_seconds(),
    }))
}

/// A report of something shown.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct NewReport {
    /// The kind of thing, such as `social.comment`.
    pub kind: String,
    pub target_id: Uuid,
    /// `spam`, `abuse`, `illegal`, or `other`.
    pub reason: String,
}

/// Report something shown. Reports are weighted by the reporter's trust level, and enough
/// weight hides the text until a person has looked.
#[utoipa::path(
    post,
    path = "/reports",
    tag = "moderation",
    params(riffle_service_idempotency::Key),
    request_body = NewReport,
    responses((status = 202))
)]
async fn report(
    State(area): State<Moderation>,
    actor: Actor,
    key: Key,
    Body(body): Body<NewReport>,
) -> Result<Response> {
    if !matches!(body.reason.as_str(), "spam" | "abuse" | "illegal" | "other") {
        return Err(Problem::field_malformed("reason"));
    }
    let shown = area.shown(&body.kind, body.target_id).await?;
    if shown.author == actor.user {
        return Err(Problem::invalid("moderation.own_text", "This is your own."));
    }
    let settings = &area.inner.settings;
    let (kind, target_id) = (body.kind.clone(), body.target_id);
    let (reporter, author, text) = (actor.user, shown.author, shown.text.clone());
    let weight = settings.report_weight(actor.trust);
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let answer = once(
        &mut tx,
        &actor,
        &key,
        body,
        StatusCode::ACCEPTED,
        move |tx, body| {
            Box::pin(async move {
                let reported = sqlx::query!(
                    "INSERT INTO reports (report_id, reporter_id, kind, target_id, author_id, reason, \
                         text_reported, weight) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
                    Uuid::now_v7(),
                    reporter.0,
                    body.kind,
                    body.target_id,
                    author.0,
                    body.reason,
                    text,
                    weight
                )
                .execute(&mut **tx)
                .await;
                if reported.as_ref().is_err_and(problem::is_unique_violation) {
                    return Err(Problem::conflict(
                        "moderation.reported",
                        "You have reported this already.",
                    ));
                }
                reported?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;

    let mut tx = area.inner.db.begin().await?;
    let weighed = sqlx::query_scalar!(
        r#"SELECT coalesce(sum(weight), 0) AS "weight!" FROM reports
           WHERE kind = $1 AND target_id = $2 AND resolved_at IS NULL"#,
        kind,
        target_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if weighed >= settings.hide_at_weight {
        area.hold(&mut tx, &kind, target_id, &shown, "reports")
            .await?;
    }
    tx.commit().await?;
    Ok(answer)
}

/// Everyone the user has blocked, a page at a time.
#[utoipa::path(
    get,
    path = "/blocks",
    tag = "moderation",
    params(PageRequest),
    responses((status = 200, body = Page<UserId>))
)]
async fn list_blocks(
    State(area): State<Moderation>,
    actor: Actor,
    InQuery(page): InQuery<PageRequest>,
) -> Result<Json<Page<UserId>>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let blocked = sqlx::query_scalar!(
        "SELECT blocked_id FROM blocks WHERE blocker_id = $1 AND ($2::uuid IS NULL OR blocked_id > $2) \
         ORDER BY blocked_id LIMIT $3",
        actor.user.0,
        page.after::<Uuid>()?,
        page.size() + 1
    )
    .fetch_all(&mut *tx)
    .await?;
    let blocked = blocked.into_iter().map(UserId).collect();
    Ok(Json(Page::new(blocked, page.size(), |user: &UserId| {
        user.0
    })))
}

/// Block a user: nothing they write is shown to the one who blocked them.
#[utoipa::path(
    put,
    path = "/blocks/{user_id}",
    tag = "moderation",
    params(
        ("user_id" = UserId, Path, description = "The user to block."),
        riffle_service_idempotency::Key
    ),
    responses((status = 204))
)]
async fn block(
    State(area): State<Moderation>,
    actor: Actor,
    key: Key,
    InPath(blocked): InPath<UserId>,
) -> Result<Response> {
    if blocked == actor.user {
        return Err(Problem::invalid("moderation.own_text", "This is your own."));
    }
    let blocker = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let answer = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                sqlx::query!(
                    "INSERT INTO blocks (blocker_id, blocked_id) VALUES ($1, $2) ON CONFLICT DO NOTHING",
                    blocker.0,
                    blocked.0
                )
                .execute(&mut **tx)
                .await?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(answer)
}

/// Stop blocking a user.
#[utoipa::path(
    delete,
    path = "/blocks/{user_id}",
    tag = "moderation",
    params(
        ("user_id" = UserId, Path, description = "The user to stop blocking."),
        riffle_service_idempotency::Key
    ),
    responses((status = 204))
)]
async fn unblock(
    State(area): State<Moderation>,
    actor: Actor,
    key: Key,
    InPath(blocked): InPath<UserId>,
) -> Result<Response> {
    let blocker = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let answer = once(
        &mut tx,
        &actor,
        &key,
        (),
        StatusCode::NO_CONTENT,
        move |tx, ()| {
            Box::pin(async move {
                sqlx::query!(
                    "DELETE FROM blocks WHERE blocker_id = $1 AND blocked_id = $2",
                    blocker.0,
                    blocked.0
                )
                .execute(&mut **tx)
                .await?;
                Ok(())
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(answer)
}

/// Carries out what the check and the decisions wrote into the outboxes: what the check
/// wrote down joins the review queue, and an action is taken where the text lives. Both are
/// safe to repeat, as delivery at least once requires.
#[async_trait]
impl Consumer for Moderation {
    fn name(&self) -> &'static str {
        "moderation.queue"
    }

    async fn consume(&self, event: &Relayed) -> Result<()> {
        if event.kind == CHECKED {
            let checked: Checked =
                serde_json::from_value(event.payload.clone()).map_err(Problem::internal)?;
            let mut tx = self.inner.db.begin().await?;
            checked
                .record(&mut tx, event.event_id, event.created_at)
                .await?;
            tx.commit().await?;
        } else if event.is(AREA, notices::COUNTERED) {
            let takedown = event.payload["takedown_id"]
                .as_str()
                .and_then(|id| id.parse().ok())
                .ok_or_else(|| Problem::internal("a counter-notice event names no notice"))?;
            self.forward(takedown).await?;
        } else if event.is(AREA, ACTION) {
            let action: Action =
                serde_json::from_value(event.payload.clone()).map_err(Problem::internal)?;
            let (kind, id) = (action.kind.as_str(), action.target_id);
            let holder = self.holder(kind)?;
            match action.act {
                Act::Hide => holder.hide(kind, id).await?,
                Act::Restore => holder.restore(kind, id).await?,
                Act::Remove => holder.remove(kind, id).await?,
            }
            // A removed text costs its author a level. An author erased since the decision
            // has no level left to lose.
            if let (Act::Remove, Some(author)) = (action.act, event.user_id) {
                let refreshed = self.refresh_trust(UserId(author)).await;
                if !refreshed
                    .as_ref()
                    .is_err_and(|problem| problem.status() == StatusCode::NOT_FOUND)
                {
                    refreshed?;
                }
            }
        }
        Ok(())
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
                'takedowns', (SELECT coalesce(jsonb_agg(jsonb_build_object('takedown_id', takedown_id,
                        'kind', kind, 'target_id', target_id, 'claimant_name', claimant_name, 'work', work,
                        'received_at', received_at, 'state', state, 'countered_at', countered_at,
                        'restore_after', restore_after)), '[]')
                    FROM takedowns WHERE author_id = $1)
            ) AS "exported!""#,
            user.0
        )
        .fetch_one(&mut *tx)
        .await?;
        Ok(exported)
    }

    /// The user's blocks, the queue's copies of their text, reports about them, their keys,
    /// and the events about them go. A report they made stands without their name, and a
    /// copyright notice about their text stays as the claimant's record, without theirs.
    async fn erase(&self, erasure: &mut PgConnection, user: UserId) -> Result<()> {
        for statement in [
            "DELETE FROM blocks WHERE $1 IN (blocker_id, blocked_id)",
            "DELETE FROM reports WHERE author_id = $1",
            "UPDATE reports SET reporter_id = NULL WHERE reporter_id = $1",
            "DELETE FROM review_queue WHERE author_id = $1",
            "UPDATE takedowns SET author_id = NULL, counter_name = NULL, counter_address = NULL, \
                 counter_phone = NULL, counter_signature = NULL WHERE author_id = $1",
        ] {
            sqlx::query(statement)
                .bind(user.0)
                .execute(&mut *erasure)
                .await?;
        }
        Ok(db::delete_owned(erasure, &["outbox", "idempotency_keys"], user).await?)
    }
}
