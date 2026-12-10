//! The models area: a language model as a front end to the search language.
//!
//! A person's words go to a model, which proposes a search expression; the core's parser
//! checks it before anyone sees it, so the model never answers a question itself and a
//! proposal is only ever something the person can read, change, and run with the search
//! every client uses. The model is told the game and, when the person asks for it and has
//! agreed to it, their own lists, read as them; it is never given anyone else's data
//! (ADR 0038). Each request costs money, so each person's are counted against a limit of
//! their own, and each proposal is counted where the service's telemetry can watch the
//! area's cost: one event of the target `riffle::models` with the field
//! `proposals = 1` for each.
//!
//! Which model, and through which provider, is the owner's to choose. Until one is
//! configured, every proposal is refused, and so is the consent to let a model read a
//! person's lists, which names the provider; anyone may ask which provider it is.

#![forbid(unsafe_code)]

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use riffle_core_api::QueryError;
use riffle_service_changes::Consents;
use riffle_service_kernel::db::{self, Database, Settings as DatabaseSettings};
use riffle_service_kernel::request::{Body, bounded};
use riffle_service_kernel::{Actor, Problem, Result, UserId, Wired};
use riffle_service_limits::{Limit, Limiter};
use riffle_service_lists::{Lists, SharedList};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

/// The area's name, which is also its schema's.
pub const AREA: &str = "models";

/// The area's migrations.
pub static MIGRATIONS: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// The longest request read, in characters.
pub const WORDS_LENGTH_MOST: usize = 500;

pub use riffle_service_accounts::LISTS_FOR_MODELS;

/// The refusal of a request to give a model a person's lists without their consent.
pub const CONSENT_REQUIRED: &str = "models.consent_required";

/// How many proposals one person may ask for in an hour. There is no use to learn from yet,
/// so this is a guess to revisit once there is.
const PROPOSALS: Limit = Limit {
    name: "models.proposals",
    requests: 30,
    window: Duration::from_secs(3600),
};

/// What a model is asked.
pub struct Asked {
    /// The game's code, such as `mtg`.
    pub game: String,
    /// The person's words.
    pub words: String,
    /// The person's own lists, when they asked for them to be used.
    pub lists: Vec<SharedList>,
}

/// A language model that turns words into a search expression.
#[async_trait]
pub trait Model: Send + Sync {
    /// The company the model's requests are sent to, as the consent names it.
    fn provider(&self) -> &str;

    /// Propose an expression in the search language for what was asked.
    async fn propose(&self, asked: &Asked) -> Result<String>;
}

/// The models area, as the binary holds it.
#[derive(Clone)]
pub struct Models {
    inner: Arc<Inner>,
}

struct Inner {
    db: Database,
    lists: Lists,
    model: Option<Arc<dyn Model>>,
    /// Whether a person lets a model read their lists.
    consents: Wired<dyn Consents>,
}

impl Models {
    /// The area over a database and a model, if one is configured.
    pub fn new(
        database: &DatabaseSettings,
        lists: Lists,
        model: Option<Arc<dyn Model>>,
    ) -> std::result::Result<Self, String> {
        let role = db::runtime_role(AREA);
        let db = Database::connect(database, &role).map_err(|error| format!("{role}: {error}"))?;
        Ok(Self {
            inner: Arc::new(Inner {
                db,
                lists,
                model,
                consents: Wired::new(),
            }),
        })
    }

    /// Hand over what answers whether a person lets the service read a set of their data,
    /// which is asked before a model is given their lists. The binary calls this once;
    /// unwired, no one's lists are given.
    pub fn wire_consents(&self, consents: Arc<dyn Consents>) {
        self.inner.consents.set(&[consents]);
    }

    /// Whether a person lets a model read their lists.
    async fn lists_given(&self, user: UserId) -> Result<bool> {
        match self.inner.consents.get().first() {
            Some(consents) => consents.readable(user, LISTS_FOR_MODELS).await,
            None => Ok(false),
        }
    }

    /// The area's routes, to be served under `/v1/models`.
    pub fn router(&self) -> OpenApiRouter {
        OpenApiRouter::new()
            .routes(routes!(propose))
            .routes(routes!(read_provider))
            .with_state(self.clone())
    }

    /// What counts the area's requests against its limits.
    pub fn limiter(&self) -> Limiter {
        Limiter::new(riffle_service_limits::Postgres(self.inner.db.clone()))
    }
}

/// Who a model's requests are sent to.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Provider {
    /// The company the consent `server_readable:lists_for_models` names; null while no model
    /// is configured, when that consent cannot be given.
    pub provider: Option<String>,
}

/// Which company a model's requests are sent to, for the words of the consent that lets it
/// read a person's lists. It needs no account.
#[utoipa::path(
    get,
    path = "/provider",
    tag = "models",
    responses((status = 200, body = Provider))
)]
async fn read_provider(State(area): State<Models>) -> Json<Provider> {
    Json(Provider {
        provider: area
            .inner
            .model
            .as_ref()
            .map(|model| model.provider().to_owned()),
    })
}

/// A request for a search.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Request {
    /// The game's code, such as `mtg`.
    pub game: String,
    /// What the person is looking for, in their own words.
    pub words: String,
    /// Whether the model may read the person's own lists, which needs their consent
    /// `server_readable:lists_for_models`.
    #[serde(default)]
    pub with_my_lists: bool,
}

/// A proposed search, checked by the core's parser.
#[derive(Debug, Serialize, Deserialize, ToSchema)]
pub struct Proposal {
    /// The expression, to run with the search or to change first.
    pub expression: String,
    /// What the parser found wrong with it, in the core's error format; empty when it reads.
    #[schema(value_type = Vec<Object>)]
    pub problems: Vec<QueryError>,
}

/// Turn words into a search expression the person can read, change, and run.
#[utoipa::path(
    post,
    path = "/proposals",
    tag = "models",
    request_body = Request,
    responses((status = 200, body = Proposal))
)]
async fn propose(
    State(area): State<Models>,
    actor: Actor,
    Body(request): Body<Request>,
) -> Result<Json<Proposal>> {
    let Some(model) = &area.inner.model else {
        return Err(Problem::unavailable(
            "models.unavailable",
            "No model is configured.",
        ));
    };
    let words = bounded("words", &request.words, WORDS_LENGTH_MOST)?;
    if request.with_my_lists && !area.lists_given(actor.user).await? {
        return Err(Problem::new(
            StatusCode::FORBIDDEN,
            CONSENT_REQUIRED,
            "A model may read your lists only once you agree to it.",
        )
        .with("purpose", format!("server_readable:{LISTS_FOR_MODELS}")));
    }
    area.limiter()
        .check(&PROPOSALS, &format!("user:{}", actor.user))
        .await?;
    let lists = if request.with_my_lists {
        area.inner.lists.own_lists(actor.user).await?
    } else {
        Vec::new()
    };
    let asked = Asked {
        game: request.game,
        words: words.to_owned(),
        lists,
    };
    let expression = model.propose(&asked).await?;
    tracing::info!(
        target: "riffle::models",
        proposals = 1_u64,
        game = %asked.game,
        "a model proposed a search"
    );
    let problems = riffle_core_query::check(&asked.game, &expression);
    Ok(Json(Proposal {
        expression,
        problems,
    }))
}
