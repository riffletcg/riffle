//! Handles a user claims as theirs in a source's public results. A claim hides the handle's
//! results at once. Showing them, linked to the user's profile, needs proof the service checks
//! itself: the user places the claim's code on their profile at the source, and the service
//! reads that page once, through the egress guard, and finds it there. Where a source keeps
//! its profile pages is read from the private players release. A user whose verified claim
//! another user's verification takes is told, through the outbox, as [`HANDLE_TAKEN`].

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use riffle_service_egress::{Egress, Names};
use riffle_service_kernel::request::{Body, InPath, bounded};
use riffle_service_kernel::{Actor, Problem, Result, UserId, secret};
use riffle_service_outbox::publish;
use riffle_service_releases::released;
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use url::Url;
use utoipa::ToSchema;
use uuid::Uuid;

use crate::Accounts;

/// The kind of outbox event that says a user's verified claim of a handle was taken by
/// someone else's verification, with the claim's `source` and `handle`, so they can be told.
pub const HANDLE_TAKEN: &str = "accounts.handle_taken";

/// The most letters a source's id and a handle have.
const SOURCE_MOST: usize = 40;
const HANDLE_MOST: usize = 100;

/// The most of a profile page read when looking for a code.
const PAGE_MOST: usize = 256 * 1024;

/// What reads a profile page at a source: [`ProfilePages`] in a running service, and a
/// double in tests.
#[async_trait]
pub trait Profiles: Send + Sync {
    /// The text of the page, empty when it did not answer with one.
    async fn page(&self, url: &Url) -> Result<String>;
}

/// Profile pages, read over the web through the egress guard.
pub struct ProfilePages {
    egress: Egress,
}

impl ProfilePages {
    /// The reader of profile pages.
    pub fn new() -> std::result::Result<Self, String> {
        Ok(Self {
            egress: Egress::new(Names::System, "Riffle handle check (https://riffle.gg)")?,
        })
    }
}

#[async_trait]
impl Profiles for ProfilePages {
    async fn page(&self, url: &Url) -> Result<String> {
        let (status, text) = self.egress.read(url, PAGE_MOST).await?;
        Ok(if (200..300).contains(&status) {
            text
        } else {
            String::new()
        })
    }
}

/// The address of a handle's profile page: the source's address, from the players release,
/// with the handle in it. A source with none cannot verify claims.
async fn profile_page(accounts: &Accounts, source: &str, handle: &str) -> Result<Url> {
    let address = accounts
        .profile_address(source)
        .await?
        .ok_or_else(unverifiable)?;
    let handle = utf8_percent_encode(handle, NON_ALPHANUMERIC).to_string();
    address
        .replace("{handle}", &handle)
        .parse()
        .ok()
        .filter(|url: &Url| url.scheme() == "https")
        .ok_or_else(unverifiable)
}

fn unverifiable() -> Problem {
    Problem::unavailable(
        "accounts.handle_unverifiable",
        "Riffle cannot check handles from this source yet.",
    )
}

/// A source whose handles a claim can be verified against.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct HandleSource {
    /// The source's id, as a claim names it, such as `melee`.
    pub source: String,
    /// The source's own name, as it writes it, such as `Melee`.
    pub title: String,
    /// The ids of the games its results are of, such as `mtg` and `fab`.
    pub games: Vec<String>,
    /// The address of a player's profile page at the source, with `{handle}` where the
    /// handle goes: the page a claimant places the claim's code on.
    pub profile_url: String,
}

/// The sources whose handles a claim can be verified against, in order of their ids: those
/// the served players release gives a profile page. Anyone may read them, and any cache may
/// keep them until the release changes.
#[utoipa::path(get, path = "/handles/sources", tag = "accounts",
    responses((status = 200, body = [HandleSource])))]
pub(crate) async fn list_sources(
    State(accounts): State<Accounts>,
    headers: HeaderMap,
) -> Result<Response> {
    let (release, sources) = accounts.verifiable_sources().await?;
    Ok(released(&release, &headers, sources))
}

/// A handle to claim.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct HandleClaimed {
    /// The source whose results name the handle, such as `melee`, up to forty lowercase
    /// letters, digits, dashes, and underscores.
    #[schema(min_length = 1, max_length = 40)]
    pub source: String,
    /// The handle, as the source shows it, up to a hundred letters.
    #[schema(min_length = 1, max_length = 100)]
    pub handle: String,
}

/// A claim of a handle, as its claimant sees it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct HandleClaim {
    /// The claim.
    pub claim_id: Uuid,
    /// The source whose results name the handle.
    pub source: String,
    /// The handle.
    pub handle: String,
    /// The code to place on the handle's profile at the source, to verify the claim.
    pub proof: String,
    /// `hidden`: the handle's results are hidden from everyone, unless another claim of it is
    /// verified. `verified`: the service found the code on the handle's profile, and the
    /// results are shown linked to the claimant's profile, until someone else's claim of the
    /// handle is verified, which hides this one again.
    pub state: String,
    /// When the handle was claimed.
    #[serde(with = "time::serde::rfc3339")]
    pub claimed_at: OffsetDateTime,
    /// When the claim was verified, if it has been.
    #[serde(with = "time::serde::rfc3339::option")]
    pub verified_at: Option<OffsetDateTime>,
}

/// The reader's claim, if it is theirs.
async fn claim_of(accounts: &Accounts, actor: &Actor, claim_id: Uuid) -> Result<HandleClaim> {
    let mut tx = accounts.inner.db.acting_as(actor).await?;
    sqlx::query_as!(
        HandleClaim,
        "SELECT claim_id, source, handle, proof, state, claimed_at, verified_at FROM handle_claims \
         WHERE claim_id = $1",
        claim_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(Problem::not_found)
}

/// The handles the reader has claimed.
#[utoipa::path(get, path = "/handles", tag = "accounts", responses((status = 200, body = [HandleClaim])))]
pub(crate) async fn list_claims(
    State(accounts): State<Accounts>,
    actor: Actor,
) -> Result<Json<Vec<HandleClaim>>> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let claims = sqlx::query_as!(
        HandleClaim,
        "SELECT claim_id, source, handle, proof, state, claimed_at, verified_at FROM handle_claims \
         ORDER BY claimed_at, claim_id"
    )
    .fetch_all(&mut *tx)
    .await?;
    Ok(Json(claims))
}

/// Claim a handle, which hides its results at once. Claiming it again gives the same claim.
#[utoipa::path(post, path = "/handles", tag = "accounts", request_body = HandleClaimed,
    responses((status = 201, body = HandleClaim)))]
pub(crate) async fn claim(
    State(accounts): State<Accounts>,
    actor: Actor,
    Body(claimed): Body<HandleClaimed>,
) -> Result<(StatusCode, Json<HandleClaim>)> {
    let source = bounded("source", &claimed.source, SOURCE_MOST)?;
    if !source.chars().all(|letter| {
        letter.is_ascii_lowercase() || letter.is_ascii_digit() || "-_".contains(letter)
    }) {
        return Err(Problem::field_malformed("source"));
    }
    let handle = bounded("handle", &claimed.handle, HANDLE_MOST)?;
    if handle.contains('\n') {
        return Err(Problem::field_malformed("handle"));
    }
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    sqlx::query!(
        "INSERT INTO handle_claims (claim_id, user_id, source, handle, proof) VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (user_id, source, handle) DO NOTHING",
        Uuid::now_v7(),
        actor.user.0,
        source,
        handle,
        secret::generate("riffle-proof")
    )
    .execute(&mut *tx)
    .await?;
    let claimed = sqlx::query_as!(
        HandleClaim,
        "SELECT claim_id, source, handle, proof, state, claimed_at, verified_at FROM handle_claims \
         WHERE user_id = $1 AND source = $2 AND handle = $3",
        actor.user.0,
        source,
        handle
    )
    .fetch_one(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(claimed)))
}

/// Verify a claim: the service reads the handle's profile page at the source once and looks
/// for the claim's code there. Once verified, the handle's results are shown linked to the
/// reader's profile, and any claim of the handle verified before is hidden again, its
/// claimant told so.
#[utoipa::path(post, path = "/handles/{claim_id}/verification", tag = "accounts",
    params(("claim_id" = Uuid, Path, description = "The claim.")),
    responses((status = 200, body = HandleClaim)))]
pub(crate) async fn verify(
    State(accounts): State<Accounts>,
    actor: Actor,
    InPath(claim_id): InPath<Uuid>,
) -> Result<Json<HandleClaim>> {
    let found = claim_of(&accounts, &actor, claim_id).await?;
    if found.state == "verified" {
        return Ok(Json(found));
    }
    let profiles = accounts.inner.profiles.as_ref().ok_or_else(unverifiable)?;
    let url = profile_page(&accounts, &found.source, &found.handle).await?;
    let page = profiles.page(&url).await?;
    if !page.contains(&found.proof) {
        return Err(Problem::conflict(
            "accounts.handle_proof_missing",
            "The code is not on the handle's profile page at the source.",
        ));
    }
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let taken = sqlx::query_scalar!(
        r#"SELECT verify_claim AS "user_id!" FROM verify_claim($1)"#,
        claim_id
    )
    .fetch_all(&mut *tx)
    .await?;
    let lost = serde_json::json!({ "source": found.source, "handle": found.handle });
    for user in taken {
        publish(&mut tx, HANDLE_TAKEN, Some(UserId(user)), &lost).await?;
    }
    tx.commit().await?;
    Ok(Json(claim_of(&accounts, &actor, claim_id).await?))
}

/// Give up a claim: it no longer hides the handle's results or links them to the reader.
#[utoipa::path(delete, path = "/handles/{claim_id}", tag = "accounts",
    params(("claim_id" = Uuid, Path, description = "The claim.")), responses((status = 204)))]
pub(crate) async fn drop_claim(
    State(accounts): State<Accounts>,
    actor: Actor,
    InPath(claim_id): InPath<Uuid>,
) -> Result<StatusCode> {
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let dropped = sqlx::query!("DELETE FROM handle_claims WHERE claim_id = $1", claim_id)
        .execute(&mut *tx)
        .await?;
    if dropped.rows_affected() == 0 {
        return Err(Problem::not_found());
    }
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
