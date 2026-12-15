//! Copyright notices and counter-notices, as 17 U.S.C. 512 sets them out.
//!
//! A notice needs no account. It must give what 512(c)(3) asks: the work, the material (the
//! thing the notice names), the claimant's name, postal address, phone, and email, the two
//! statements affirmed, and a typed full name as the signature. The text it names is hidden at
//! once, and its author is told, with the notice's number, the claimant's name, and the work;
//! never the claimant's address, phone, or email.
//!
//! The author may answer with a counter-notice that gives what 512(g)(3) asks: their name,
//! postal address, and phone, the two statements affirmed, and a typed full name. It is sent on
//! to the claimant by mail, or, while no mail provider is configured, waits in the staff's list
//! until staff send it on by hand. The text is shown again [`RESTORED_AFTER_WEEKDAYS`] weekdays
//! later, unless staff mark first that the claimant has gone to court. An author whose upheld
//! notices reach [`Settings::upheld_notices_end_posting`](crate::Settings) posts no more text
//! others can read.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use riffle_service_idempotency::{Key, once};
use riffle_service_kernel::request::{Body, Client, InPath, bounded};
use riffle_service_kernel::{Actor, Problem, Result, UserId};
use riffle_service_limits::address_subject;
use riffle_service_mail::Message;
use riffle_service_notifications::{Notice, kinds, notice};
use riffle_service_outbox::publish;
use serde::{Deserialize, Serialize};
use time::{Duration, OffsetDateTime, Weekday};
use utoipa::ToSchema;
use uuid::Uuid;

use crate::{Act, Moderation, NOTICES_PER_ADDRESS};

/// The kind of event that sends a counter-notice on to the claimant once it is kept.
pub(crate) const COUNTERED: &str = "moderation.countered";

/// How many weekdays after a counter-notice the text is shown again. The law asks for ten to
/// fourteen business days (512(g)(2)(C)); twelve weekdays leave room for the two federal
/// holidays at most that fall within them, so it is never fewer than ten.
pub const RESTORED_AFTER_WEEKDAYS: u32 = 12;

/// The most characters of a name, an address, a phone, or a signature.
const PERSON_MOST: usize = 200;

/// The most characters of an address, which may run to several lines.
const ADDRESS_MOST: usize = 500;

/// The most characters of the work a notice names.
const WORK_MOST: usize = 2000;

/// A copyright notice about something shown, with what 512(c)(3) asks of it.
#[derive(Debug, Deserialize, ToSchema)]
pub struct NewTakedown {
    /// The kind of thing the notice names, such as `social.comment`.
    pub kind: String,
    /// The thing the notice names.
    pub target_id: Uuid,
    /// The copyrighted work the claimant says is copied.
    pub work: String,
    pub claimant_name: String,
    /// The claimant's postal address.
    pub claimant_address: String,
    pub claimant_phone: String,
    pub claimant_email: String,
    /// "I believe in good faith that this use is not authorised by the copyright owner, its
    /// agent, or the law." Must be true.
    pub good_faith: bool,
    /// "The information in this notice is accurate, and under penalty of perjury, I am the
    /// owner or authorised to act for the owner." Must be true.
    pub accurate: bool,
    /// The claimant's full name, typed as their signature.
    pub signature: String,
}

/// What a claimant is told: the notice's number, for any letter that follows.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct TakedownReceived {
    pub takedown_id: Uuid,
}

/// A counter-notice from the author of what a notice named, with what 512(g)(3) asks of it.
/// The claimant is sent the name, address, and phone in it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct CounterNotice {
    /// The author's full name.
    pub name: String,
    /// The author's postal address.
    pub address: String,
    pub phone: String,
    /// "Under penalty of perjury, I believe in good faith that this was removed by mistake or
    /// misidentification." Must be true.
    pub mistake: bool,
    /// Consent to the jurisdiction of the federal district court for the author's address
    /// (or, outside the United States, any district where Riffle may be found), and to accept
    /// service from the claimant. Must be true.
    pub consent: bool,
    /// The author's full name, typed as their signature.
    pub signature: String,
}

/// A notice about the reader's own text, as its author sees it: never the claimant's address,
/// phone, or email.
#[derive(Debug, Serialize, Deserialize, ToSchema, sqlx::FromRow)]
pub struct AuthorTakedown {
    /// The notice's number.
    pub takedown_id: Uuid,
    pub kind: String,
    pub target_id: Uuid,
    pub claimant_name: String,
    /// The work the claimant says is copied.
    pub work: String,
    #[serde(with = "time::serde::rfc3339")]
    pub received_at: OffsetDateTime,
    /// `received`, `upheld`, `rejected`, `countered`, `in_court`, or `restored`.
    pub state: String,
    /// When the author's counter-notice was kept.
    #[serde(with = "time::serde::rfc3339::option")]
    pub countered_at: Option<OffsetDateTime>,
    /// When the text is shown again, unless the claimant goes to court first.
    #[serde(with = "time::serde::rfc3339::option")]
    pub restore_after: Option<OffsetDateTime>,
}

const AUTHOR_VIEW: &str = "takedown_id, kind, target_id, claimant_name, work, received_at, state, countered_at, restore_after";

/// Refuse a statement the form asks for that was not affirmed, naming it.
fn affirmed(field: &str, affirmed: bool) -> Result<()> {
    if affirmed {
        Ok(())
    } else {
        Err(Problem::invalid(
            "moderation.statement_unaffirmed",
            "Each statement must be affirmed.",
        )
        .with("field", field))
    }
}

/// When a text countered at a moment is shown again: [`RESTORED_AFTER_WEEKDAYS`] weekdays on,
/// at the same time of day.
pub fn restoration(countered: OffsetDateTime) -> OffsetDateTime {
    let mut day = countered;
    let mut weekdays = 0;
    while weekdays < RESTORED_AFTER_WEEKDAYS {
        day += Duration::days(1);
        if !matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday) {
            weekdays += 1;
        }
    }
    day
}

/// Send a copyright notice. It needs no account. The thing it names is hidden at once and
/// goes before a person, its author is told, and the notice is kept as it was received.
///
/// It takes no `Idempotency-Key`: a key belongs to an account, and a claimant has none. The
/// limit per address bounds what a notice sent again can do.
#[utoipa::path(
    post,
    path = "/takedowns",
    tag = "moderation",
    request_body = NewTakedown,
    responses((status = 202, body = TakedownReceived))
)]
pub(crate) async fn file_takedown(
    State(area): State<Moderation>,
    client: Client,
    Body(body): Body<NewTakedown>,
) -> Result<Response> {
    area.inner
        .limiter
        .check(&NOTICES_PER_ADDRESS, &address_subject(&client))
        .await?;
    let work = bounded("work", &body.work, WORK_MOST)?;
    let name = bounded("claimant_name", &body.claimant_name, PERSON_MOST)?;
    let address = bounded("claimant_address", &body.claimant_address, ADDRESS_MOST)?;
    let phone = bounded("claimant_phone", &body.claimant_phone, PERSON_MOST)?;
    let email = bounded("claimant_email", &body.claimant_email, PERSON_MOST)?;
    if !email.contains('@') {
        return Err(Problem::field_malformed("claimant_email"));
    }
    affirmed("good_faith", body.good_faith)?;
    affirmed("accurate", body.accurate)?;
    let signature = bounded("signature", &body.signature, PERSON_MOST)?;
    let shown = area.shown(&body.kind, body.target_id).await?;
    let takedown_id = Uuid::now_v7();
    let mut tx = area.inner.db.begin().await?;
    sqlx::query!(
        "INSERT INTO takedowns (takedown_id, kind, target_id, author_id, claimant_name, claimant_address, \
             claimant_phone, claimant_email, work, signature) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        takedown_id,
        body.kind,
        body.target_id,
        shown.author.0,
        name,
        address,
        phone,
        email,
        work,
        signature
    )
    .execute(&mut *tx)
    .await?;
    area.hold(&mut tx, &body.kind, body.target_id, &shown, "takedown")
        .await?;
    let told = Notice {
        kind: &kinds::COPYRIGHT_NOTICE,
        payload: serde_json::json!({
            "takedown_id": takedown_id, "kind": body.kind, "target_id": body.target_id,
            "claimant_name": name, "work": work,
        }),
    };
    notice(&mut tx, shown.author, &told).await?;
    tx.commit().await?;
    Ok((StatusCode::ACCEPTED, Json(TakedownReceived { takedown_id })).into_response())
}

/// A copyright notice about the reader's own text, which its author reads by the number they
/// were told.
#[utoipa::path(
    get,
    path = "/takedowns/{takedown_id}",
    tag = "moderation",
    params(("takedown_id" = Uuid, Path, description = "The notice.")),
    responses((status = 200, body = AuthorTakedown))
)]
pub(crate) async fn read_takedown(
    State(area): State<Moderation>,
    actor: Actor,
    InPath(takedown_id): InPath<Uuid>,
) -> Result<Json<AuthorTakedown>> {
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let found: Option<AuthorTakedown> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {AUTHOR_VIEW} FROM takedowns WHERE takedown_id = $1 AND author_id = $2"
    )))
    .bind(takedown_id)
    .bind(actor.user.0)
    .fetch_optional(&mut *tx)
    .await?;
    found.map(Json).ok_or_else(Problem::not_found)
}

/// Answer a copyright notice about one's own text with a counter-notice. It is sent on to the
/// claimant, with the name, address, and phone in it, and the text is shown again on the day
/// the answer gives unless the claimant goes to court first.
#[utoipa::path(
    post,
    path = "/takedowns/{takedown_id}/counter-notice",
    tag = "moderation",
    params(
        ("takedown_id" = Uuid, Path, description = "The notice."),
        riffle_service_idempotency::Key
    ),
    request_body = CounterNotice,
    responses((status = 202, body = AuthorTakedown))
)]
pub(crate) async fn counter_takedown(
    State(area): State<Moderation>,
    actor: Actor,
    key: Key,
    InPath(takedown_id): InPath<Uuid>,
    Body(body): Body<CounterNotice>,
) -> Result<Response> {
    bounded("name", &body.name, PERSON_MOST)?;
    bounded("address", &body.address, ADDRESS_MOST)?;
    bounded("phone", &body.phone, PERSON_MOST)?;
    affirmed("mistake", body.mistake)?;
    affirmed("consent", body.consent)?;
    bounded("signature", &body.signature, PERSON_MOST)?;
    let author = actor.user;
    let mut tx = area.inner.db.acting_as(&actor).await?;
    let answer = once(
        &mut tx,
        &actor,
        &key,
        body,
        StatusCode::ACCEPTED,
        move |tx, body| {
            Box::pin(async move {
                let now = OffsetDateTime::now_utc();
                let countered: AuthorTakedown = sqlx::query_as(sqlx::AssertSqlSafe(format!(
                    "UPDATE takedowns SET state = 'countered', counter_name = $3, counter_address = $4, \
                         counter_phone = $5, counter_signature = $6, countered_at = $7, restore_after = $8 \
                     WHERE takedown_id = $1 AND author_id = $2 AND state IN ('received', 'upheld') \
                     RETURNING {AUTHOR_VIEW}"
                )))
                .bind(takedown_id)
                .bind(author.0)
                .bind(body.name.trim())
                .bind(body.address.trim())
                .bind(body.phone.trim())
                .bind(body.signature.trim())
                .bind(now)
                .bind(restoration(now))
                .fetch_optional(&mut **tx)
                .await?
                .ok_or_else(Problem::not_found)?;
                let payload = serde_json::json!({ "takedown_id": takedown_id });
                publish(tx, COUNTERED, Some(author), &payload).await?;
                Ok(countered)
            })
        },
    )
    .await?;
    tx.commit().await?;
    Ok(answer)
}

impl Moderation {
    /// Send a counter-notice on to its claimant by mail, once. While no mail provider is
    /// configured it waits, unsent, in the staff's list, and staff send it on by hand.
    pub(crate) async fn forward(&self, takedown_id: Uuid) -> Result<()> {
        if !self.inner.mailer.sends() {
            return Ok(());
        }
        let mut tx = self.inner.db.begin().await?;
        let found = sqlx::query!(
            r#"SELECT claimant_email, counter_name AS "name!", counter_address AS "address!",
                      counter_phone AS "phone!", counter_signature AS "signature!",
                      restore_after AS "restore_after!"
               FROM takedowns
               WHERE takedown_id = $1 AND forwarded_at IS NULL AND state = 'countered'
                 AND counter_name IS NOT NULL"#,
            takedown_id
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(found) = found else {
            return Ok(());
        };
        let legal = &self.inner.settings.legal_email;
        let text = format!(
            "The author of what your copyright notice {takedown_id} named has sent Riffle a \
             counter-notice.\n\nName: {}\nAddress: {}\nPhone: {}\nSigned: {}\n\n\
             They state, under penalty of perjury, that they believe in good faith that it was \
             removed by mistake or misidentification. They consent to the jurisdiction of the \
             federal district court for their address (or, outside the United States, any \
             district where Riffle may be found), and to accept service from you.\n\n\
             Riffle shows it again on {} unless, before then, you tell {legal} that you have \
             filed an action seeking a court order against them.\n",
            found.name,
            found.address,
            found.phone,
            found.signature,
            found.restore_after.date(),
        );
        self.inner
            .mailer
            .send(Message {
                to: found.claimant_email,
                subject: format!("A counter-notice to your copyright notice {takedown_id}"),
                text,
            })
            .await?;
        sqlx::query!(
            "UPDATE takedowns SET forwarded_at = now() WHERE takedown_id = $1",
            takedown_id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// Show again each text whose counter-notice's day has come, and tell its author. A notice
    /// whose claimant went to court is not in this state, and stays hidden. Then delete each
    /// decision, resolved report, and settled notice older than three years.
    pub async fn sweep(&self) -> Result<()> {
        let mut tx = self.inner.db.begin().await?;
        let due = sqlx::query!(
            "UPDATE takedowns SET state = 'restored', restored_at = now() \
             WHERE state = 'countered' AND restore_after <= now() \
             RETURNING kind, target_id, author_id"
        )
        .fetch_all(&mut *tx)
        .await?;
        for restored in due {
            sqlx::query!(
                "UPDATE review_queue SET state = 'approved', decided_at = now() \
                 WHERE kind = $1 AND target_id = $2 AND reason = 'takedown' AND state IN ('pending', 'removed')",
                restored.kind,
                restored.target_id
            )
            .execute(&mut *tx)
            .await?;
            if let Some(author) = restored.author_id {
                self.settle(
                    &mut tx,
                    &restored.kind,
                    restored.target_id,
                    UserId(author),
                    Act::Restore,
                    "restored",
                )
                .await?;
            }
        }
        // Three years is the time 17 U.S.C. 507(b) gives a civil copyright claim to be
        // brought, so a record of what was decided is kept as long as someone could still
        // sue over it. What is still open (a pending entry, an unresolved report, a notice
        // received, countered, or before a court) stays whatever its age.
        sqlx::query!(
            "DELETE FROM review_queue WHERE state <> 'pending' AND decided_at < now() - interval '3 years'"
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!("DELETE FROM reports WHERE resolved_at < now() - interval '3 years'")
            .execute(&mut *tx)
            .await?;
        sqlx::query!(
            "DELETE FROM takedowns WHERE state IN ('upheld', 'rejected', 'restored') \
             AND greatest(received_at, decided_at, upheld_at, countered_at, forwarded_at, court_action_at, \
                          restored_at) < now() - interval '3 years'"
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    /// How many of an author's notices were upheld and their text not shown again.
    pub(crate) async fn upheld_notices(&self, author: UserId) -> Result<i64> {
        Ok(sqlx::query_scalar!(
            r#"SELECT count(*) AS "count!" FROM takedowns
               WHERE author_id = $1 AND upheld_at IS NOT NULL AND restored_at IS NULL"#,
            author.0
        )
        .fetch_one(self.inner.db.pool())
        .await?)
    }
}

/// Refuse a text from an author whose upheld notices have ended their posting.
pub(crate) fn posting_ended() -> Problem {
    Problem::new(
        StatusCode::FORBIDDEN,
        "moderation.posting_ended",
        "Upheld copyright notices have ended this account's posting of text others can read.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn a_text_is_shown_again_twelve_weekdays_after_its_counter_notice() {
        for (countered, restored) in [
            // A Monday, a Friday, and a Saturday.
            (
                datetime!(2026-12-07 09:30 UTC),
                datetime!(2026-12-23 09:30 UTC),
            ),
            (
                datetime!(2026-12-11 18:00 UTC),
                datetime!(2026-12-29 18:00 UTC),
            ),
            (
                datetime!(2026-12-12 08:00 UTC),
                datetime!(2026-12-29 08:00 UTC),
            ),
        ] {
            assert_eq!(restoration(countered), restored, "{countered}");
        }
    }
}
