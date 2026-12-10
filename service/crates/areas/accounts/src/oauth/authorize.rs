//! The authorization request: an app asks, through the website, to act for the signed-in
//! user.
//!
//! The website's consent page reads the request here, shows it in plain words, and sends
//! the user's answer back. A request that names an unknown app, or an address the app did
//! not register, is refused to the website, and the user is never sent anywhere. Any other
//! fault is sent back to the app at its address, as RFC 6749 section 4.1.2.1 asks. Agreeing
//! records the grant, and before it any consent the grant needs, then sends the app a code.

use axum::Json;
use axum::extract::State;
use riffle_service_kernel::request::{Body, InQuery};
use riffle_service_kernel::{Actor, Problem, Result, Tx, UserId, secret};
use serde::{Deserialize, Serialize};
use url::Url;
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

use super::challenge_well_formed;
use super::clients::{Registered, redirect_matches};
use super::metadata::RESOURCES;
use crate::consents::{SERVER_READABLE, agree};
use crate::{Accounts, events, shape, tokens};

const CODE: &str = "rfgc";

/// An app's request, as the app put it in the address of the consent page.
#[derive(Debug, Default, Deserialize, Serialize, IntoParams, ToSchema)]
#[into_params(parameter_in = Query)]
pub struct AuthorizationRequest {
    /// Only `code`.
    pub response_type: Option<String>,
    /// The app, by the id it registered under.
    pub client_id: Option<String>,
    /// Where to send the user back to; needed when the app registered more than one.
    pub redirect_uri: Option<String>,
    /// The scopes asked for, separated by spaces, such as `lists:read collection:read`.
    pub scope: Option<String>,
    /// Whatever the app wants handed back with the answer.
    pub state: Option<String>,
    /// The S256 digest of the app's code verifier (RFC 7636).
    pub code_challenge: Option<String>,
    /// Only `S256`.
    pub code_challenge_method: Option<String>,
    /// What the tokens are for (RFC 8707): the API, unless the agent-tool server is named.
    pub resource: Option<String>,
}

/// An app, as the consent page names it.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ClientView {
    /// The app, by the id it registered under.
    pub client_id: String,
    /// The name the app gave itself, which nobody has checked.
    pub name: Option<String>,
    /// The home page the app gave, which nobody has checked.
    pub uri: Option<String>,
    /// Whether Riffle has checked the app. The consent page marks one it has not as
    /// unverified.
    pub verified: bool,
}

/// One scope asked for, in the parts the consent page words it from.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct ScopeView {
    /// Such as `lists:read`.
    pub scope: String,
    /// The area it reaches, such as `lists`.
    pub area: String,
    /// `read` or `write`.
    pub right: String,
    /// The private sets that agreeing makes readable by the service, each under the consent
    /// `server_readable:<set>` (ADR 0054). Empty for a scope that reads nothing private.
    pub readable: Vec<String>,
}

/// What the consent page shows the user about an app's request.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct AuthorizationView {
    /// The app asking.
    pub client: ClientView,
    /// Where the user is sent back to. Its host is the one thing about the app that is sure.
    pub redirect_uri: String,
    /// What the tokens will be for.
    pub resource: String,
    /// The scopes asked for, in order.
    pub scopes: Vec<ScopeView>,
    /// Whether the user has already given the app every scope it asks for.
    pub granted: bool,
}

/// The user's answer to an app's request.
#[derive(Debug, Deserialize, ToSchema)]
pub struct AuthorizationDecision {
    /// The request, as the consent page was given it.
    #[serde(flatten)]
    pub request: AuthorizationRequest,
    /// Whether the user agreed.
    pub approved: bool,
    /// The version of the words the consent page showed, which every consent the grant
    /// records is kept with.
    pub text_version: String,
}

/// Where to send the user's browser next: back to the app, with a code or a refusal.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Decided {
    /// The app's address, with the code or the refusal, the state, and the issuer.
    pub redirect_to: String,
}

/// Where the answer to a request goes: the app's address, with the state it sent.
struct ReplyTo {
    redirect: Url,
    state: Option<String>,
}

impl ReplyTo {
    /// The address to send the user back to with these parameters, the state, and the
    /// issuer (RFC 9207).
    fn with(&self, accounts: &Accounts, pairs: &[(&str, &str)]) -> String {
        let mut url = self.redirect.clone();
        {
            let mut query = url.query_pairs_mut();
            query.extend_pairs(pairs);
            if let Some(state) = &self.state {
                query.append_pair("state", state);
            }
            query.append_pair("iss", &accounts.issuer());
        }
        url.into()
    }

    /// The refusal of a request whose fault goes back to the app.
    fn refused(&self, accounts: &Accounts, error: &str, description: &str) -> Problem {
        Problem::invalid(
            "accounts.oauth_request_refused",
            "The app's request cannot be answered; send the user back to it.",
        )
        .with("error", error)
        .with(
            "redirect_to",
            self.with(
                accounts,
                &[("error", error), ("error_description", description)],
            ),
        )
    }
}

/// A request that holds together.
struct Checked {
    client: Registered,
    /// The address as the request named it, if it did.
    named: Option<String>,
    reply: ReplyTo,
    scopes: Vec<String>,
    resource: String,
    challenge: String,
}

impl Accounts {
    /// Check an app's request, in the order RFC 6749 section 4.1.2.1 sets: the app and its
    /// address first, whose faults are told only to the website; then the rest, whose
    /// faults go back to the app.
    async fn check(&self, request: &AuthorizationRequest) -> Result<Checked> {
        let client = match &request.client_id {
            Some(client_id) => self.client(client_id).await?,
            None => None,
        }
        .ok_or_else(|| {
            Problem::invalid(
                "accounts.oauth_client_unknown",
                "No app is registered by this id.",
            )
        })?;
        let named = request.redirect_uri.clone();
        let redirect = match (&named, client.redirect_uris.as_slice()) {
            (Some(given), registered)
                if registered
                    .iter()
                    .any(|known| redirect_matches(known, given)) =>
            {
                Url::parse(given).ok()
            }
            (None, [only]) => Url::parse(only).ok(),
            _ => None,
        }
        .ok_or_else(|| {
            Problem::invalid(
                "accounts.oauth_redirect_unregistered",
                "The app did not register this address to send you back to.",
            )
        })?;
        let reply = ReplyTo {
            redirect,
            state: request.state.clone(),
        };

        if request.response_type.as_deref() != Some("code") {
            return Err(reply.refused(
                self,
                "unsupported_response_type",
                "The only response type is code.",
            ));
        }
        let challenge = match (
            &request.code_challenge,
            request.code_challenge_method.as_deref(),
        ) {
            (Some(challenge), Some("S256")) if challenge_well_formed(challenge) => {
                challenge.clone()
            }
            _ => {
                return Err(reply.refused(
                    self,
                    "invalid_request",
                    "PKCE is required, with the method S256.",
                ));
            }
        };
        let mut scopes: Vec<String> = request
            .scope
            .as_deref()
            .unwrap_or_default()
            .split(' ')
            .filter(|scope| !scope.is_empty())
            .map(str::to_owned)
            .collect();
        scopes.sort();
        scopes.dedup();
        if scopes.is_empty() || !scopes.iter().all(|scope| tokens::is_scope(scope)) {
            return Err(reply.refused(
                self,
                "invalid_scope",
                "Ask for one or more scopes the service lists.",
            ));
        }
        let resource = match &request.resource {
            Some(resource) if self.is_resource(resource) => resource.clone(),
            Some(_) => {
                return Err(reply.refused(
                    self,
                    "invalid_target",
                    "The resource is not one the service issues tokens for.",
                ));
            }
            None => self.resource(RESOURCES[0].0),
        };
        Ok(Checked {
            client,
            named,
            reply,
            scopes,
            resource,
            challenge,
        })
    }

    /// The private sets a scope makes readable when it is granted: every set of the area,
    /// for a scope that reads one whose rows sync.
    pub(crate) fn readable(&self, scope: &str) -> Vec<String> {
        let Some(area) = scope.strip_suffix(":read") else {
            return Vec::new();
        };
        let wired = self.inner.private_sets.get().into_iter().flatten();
        wired
            .filter(|(owner, _)| *owner == area)
            .flat_map(|(_, sets)| sets.iter().map(|set| (*set).to_owned()))
            .collect()
    }

    /// The scopes the user has already given the app for the resource.
    async fn already_granted(
        &self,
        tx: &mut Tx,
        user: UserId,
        checked: &Checked,
    ) -> Result<Vec<String>> {
        Ok(sqlx::query_scalar!(
            "SELECT scopes FROM grants \
             WHERE user_id = $1 AND client_id = $2 AND resource = $3 AND revoked_at IS NULL",
            user.0,
            checked.client.client_id,
            checked.resource
        )
        .fetch_optional(&mut **tx)
        .await?
        .unwrap_or_default())
    }
}

/// Read an app's request for the consent page: who is asking, for what, and what agreeing
/// would make readable.
#[utoipa::path(
    get,
    path = "/oauth/authorization",
    tag = "accounts",
    params(AuthorizationRequest),
    responses((status = 200, body = AuthorizationView))
)]
pub(crate) async fn read_authorization(
    State(accounts): State<Accounts>,
    actor: Actor,
    InQuery(request): InQuery<AuthorizationRequest>,
) -> Result<Json<AuthorizationView>> {
    let checked = accounts.check(&request).await?;
    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    let held = accounts
        .already_granted(&mut tx, actor.user, &checked)
        .await?;
    let scopes = checked
        .scopes
        .iter()
        .map(|scope| {
            let (area, right) = scope.split_once(':').expect("a known scope has two parts");
            ScopeView {
                scope: scope.clone(),
                area: area.to_owned(),
                right: right.to_owned(),
                readable: accounts.readable(scope),
            }
        })
        .collect();
    Ok(Json(AuthorizationView {
        granted: checked.scopes.iter().all(|scope| held.contains(scope)),
        client: ClientView {
            client_id: checked.client.client_id,
            name: checked.client.name,
            uri: checked.client.uri,
            verified: checked.client.verified,
        },
        redirect_uri: checked.reply.redirect.into(),
        resource: checked.resource,
        scopes,
    }))
}

/// Answer an app's request with the user's decision. Agreeing needs a recent sign-in. It
/// records first every consent that makes a private set readable, then the grant, and sends
/// the app a code that works once, for a minute.
#[utoipa::path(
    post,
    path = "/oauth/authorization",
    tag = "accounts",
    request_body = AuthorizationDecision,
    responses((status = 200, body = Decided))
)]
pub(crate) async fn decide_authorization(
    State(accounts): State<Accounts>,
    actor: Actor,
    Body(decision): Body<AuthorizationDecision>,
) -> Result<Json<Decided>> {
    let checked = accounts.check(&decision.request).await?;
    if !decision.approved {
        let refused = [
            ("error", "access_denied"),
            ("error_description", "The user did not agree."),
        ];
        return Ok(Json(Decided {
            redirect_to: checked.reply.with(&accounts, &refused),
        }));
    }
    accounts.fresh(&actor)?;
    let text_version = shape::label("text_version", &decision.text_version)?;

    let mut tx = accounts.inner.db.acting_as(&actor).await?;
    for scope in &checked.scopes {
        for set in accounts.readable(scope) {
            agree(
                &mut tx,
                actor.user,
                &format!("{SERVER_READABLE}{set}"),
                &text_version,
                false,
            )
            .await?;
        }
    }
    let grant_id = sqlx::query_scalar!(
        "INSERT INTO grants (grant_id, user_id, client_id, resource, scopes) VALUES ($1, $2, $3, $4, $5) \
         ON CONFLICT (user_id, client_id, resource) WHERE revoked_at IS NULL DO UPDATE SET \
             scopes = ARRAY(SELECT DISTINCT unnest(grants.scopes || EXCLUDED.scopes) ORDER BY 1) \
         RETURNING grant_id",
        Uuid::now_v7(),
        actor.user.0,
        checked.client.client_id,
        checked.resource,
        &checked.scopes
    )
    .fetch_one(&mut *tx)
    .await?;
    let code = secret::generate(CODE);
    sqlx::query!(
        "INSERT INTO authorization_codes (code_sha256, grant_id, user_id, scopes, redirect_uri, \
             code_challenge, expires_at) \
         VALUES ($1, $2, $3, $4, $5, $6, now() + make_interval(secs => $7))",
        secret::digest(&code),
        grant_id,
        actor.user.0,
        &checked.scopes,
        checked.named,
        checked.challenge,
        accounts.inner.settings.code_lifetime.as_seconds_f64()
    )
    .execute(&mut *tx)
    .await?;
    let detail = serde_json::json!({
        "grant_id": grant_id,
        "client_id": checked.client.client_id,
        "scopes": checked.scopes,
    });
    events::record(&mut tx, actor.user, "grant_given", None, detail).await?;
    tx.commit().await?;
    Ok(Json(Decided {
        redirect_to: checked.reply.with(&accounts, &[("code", &code)]),
    }))
}
