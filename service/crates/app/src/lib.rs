//! Riffle's service: every area wired into one program.
//!
//! This crate holds wiring and configuration and nothing else. Each area is a crate of its
//! own with its tables, its routes, and the interface other areas call; this one builds
//! them in the order they depend on each other, hands each the others it may call, and puts
//! their routes behind the same few checks.

#![forbid(unsafe_code)]

pub mod config;

use std::sync::Arc;
use std::time::Duration;

use axum::extract::State;
use axum::middleware::{from_fn, from_fn_with_state};
use axum::routing::get;
use axum::{Json, Router};
use object_store::ObjectStore;
use riffle_service_accounts::{self as accounts, Accounts};
use riffle_service_catalog::{self as catalog, Catalog};
use riffle_service_changes::{Changes, Consents, Synced};
use riffle_service_channel::Channel;
use riffle_service_collection::{self as collection, Collection};
use riffle_service_consented::Feed;
use riffle_service_events::{self as events, Events};
use riffle_service_kernel::db::{self, Database};
use riffle_service_kernel::{
    Moderated, Problem, Result, UserData, UserId, Visible, problem, request,
};
use riffle_service_limits::{self as limits, Budget, Limiter};
use riffle_service_lists::{self as lists, Lists};
use riffle_service_mail::Mailer;
use riffle_service_market::{self as market, Market};
use riffle_service_metagame::{self as metagame, Metagame};
use riffle_service_models::{self as models, Model, Models};
use riffle_service_moderation::trust::{Classifier, NoClassifier};
use riffle_service_moderation::{self as moderation, Moderation};
use riffle_service_notifications::outside::Outside;
use riffle_service_notifications::{self as notifications, Notifications};
use riffle_service_outbox::Relay;
use riffle_service_overlays::{self as overlays, Overlays};
use riffle_service_payments::Payments;
use riffle_service_play::{self as play, Play};
use riffle_service_releases::Loaded;
use riffle_service_search::{self as search, Search};
use riffle_service_social::{self as social, Social};
use riffle_service_trading::{self as trading, Trading};
use serde::Serialize;
use sqlx::migrate::Migrator;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{Modify, OpenApi, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

pub use config::Config;

/// The functions each library crate installs for the areas' migrations to call.
pub const INSTALLS: &[&str] = &[
    riffle_service_outbox::INSTALL,
    riffle_service_idempotency::INSTALL,
    limits::INSTALL,
    riffle_service_releases::INSTALL,
    riffle_service_changes::INSTALL,
    riffle_service_consented::INSTALL,
];

/// Every area this program serves and its migrations, in the order they are built.
pub fn areas() -> [(&'static str, &'static Migrator); 15] {
    [
        (accounts::AREA, &accounts::MIGRATIONS),
        (catalog::AREA, &catalog::MIGRATIONS),
        (notifications::AREA, &notifications::MIGRATIONS),
        (moderation::AREA, &moderation::MIGRATIONS),
        (search::AREA, &search::MIGRATIONS),
        (social::AREA, &social::MIGRATIONS),
        (market::AREA, &market::MIGRATIONS),
        (metagame::AREA, &metagame::MIGRATIONS),
        (lists::AREA, &lists::MIGRATIONS),
        (collection::AREA, &collection::MIGRATIONS),
        (trading::AREA, &trading::MIGRATIONS),
        (play::AREA, &play::MIGRATIONS),
        (events::AREA, &events::MIGRATIONS),
        (overlays::AREA, &overlays::MIGRATIONS),
        (models::AREA, &models::MIGRATIONS),
    ]
}

/// The areas that write events for the relay to deliver.
const PUBLISHERS: &[&str] = &[accounts::AREA, social::AREA];

/// The areas that keep stored replies to requests sent twice.
const REPLAYERS: &[&str] = &[accounts::AREA];

/// What the service reaches outside itself through, each of which a test replaces.
pub struct Seams {
    pub mailer: Arc<dyn Mailer>,
    pub erasure_log: Arc<dyn ObjectStore>,
    /// What carries push messages and webhooks. With none, those channels are refused.
    pub outside: Option<Arc<dyn Outside>>,
    /// What scores a text for the automatic check.
    pub classifier: Arc<dyn Classifier>,
    /// What carries live updates between copies of the service. With none, the live stream
    /// is refused.
    pub channel: Option<Channel>,
    /// What takes supporters' payments. With none, checkouts are refused.
    pub payments: Option<Arc<dyn Payments>>,
    /// The language model that proposes searches. With none, proposals are refused.
    pub model: Option<Arc<dyn Model>>,
}

impl Seams {
    /// The seams a running service uses: those of [`Seams::quiet`], and live updates heard
    /// from the database.
    pub async fn configured(config: &Config) -> std::result::Result<Self, String> {
        let listener = db::runtime_role(notifications::AREA);
        let channel = Channel::listen(&config.database, &listener)
            .await
            .map_err(|error| format!("live updates cannot be heard as {listener}: {error}"))?;
        Ok(Self {
            channel: Some(channel),
            ..Self::quiet(config)?
        })
    }

    /// The seams of a copy that serves nobody live: mail and the erasure log as configured,
    /// and no live updates, carrier for push or webhooks, classifier, payment provider, or
    /// model.
    pub fn quiet(config: &Config) -> std::result::Result<Self, String> {
        Ok(Self {
            mailer: config.mailer()?,
            erasure_log: config.erasure_log.open()?,
            outside: None,
            classifier: Arc::new(NoClassifier),
            channel: None,
            payments: None,
            model: None,
        })
    }
}

/// Every area, built and wired.
#[derive(Clone)]
pub struct Service {
    pub accounts: Accounts,
    pub catalog: Catalog,
    pub notifications: Notifications,
    pub moderation: Moderation,
    pub search: Search,
    pub social: Social,
    pub market: Market,
    pub metagame: Metagame,
    pub lists: Lists,
    pub collection: Collection,
    pub trading: Trading,
    pub play: Play,
    pub events: Events,
    pub overlays: Overlays,
    pub models: Models,
    pub changes: Changes,
    relay: Database,
    origin: Arc<str>,
    budget: (limits::Limit, limits::Limit),
    _wired: Arc<Wiring>,
}

/// What the areas are handed of each other, kept alive here for as long as the service is.
struct Wiring {
    user_data: Vec<Arc<dyn UserData>>,
    moderated: Vec<Arc<dyn Moderated>>,
    visible: Vec<Arc<dyn Visible>>,
    synced: Vec<Arc<dyn Synced>>,
    consents: Arc<dyn Consents>,
}

impl Service {
    /// Build every area in the order they depend on each other. Nothing connects to the
    /// database until it is first used.
    pub fn build(config: &Config, seams: Seams) -> std::result::Result<Self, String> {
        let database = &config.database;
        let accounts = Accounts::new(
            database,
            accounts::Settings::at(config.origin.clone()),
            seams.mailer.clone(),
            seams.erasure_log,
            seams.payments,
        )?;
        let catalog = Catalog::new(database)?;
        let notifications = Notifications::new(
            database,
            accounts.clone(),
            seams.mailer,
            seams.outside,
            seams.channel.clone(),
        )?;
        let moderation = Moderation::new(
            database,
            config.moderation.clone(),
            accounts.clone(),
            notifications.clone(),
            seams.classifier,
        )?;
        let search = Search::new(database, catalog.clone())?;
        let social = Social::new(
            database,
            moderation.clone(),
            notifications.clone(),
            config.flags.clone(),
        )?;
        let market = Market::new(database, notifications.clone())?;
        let metagame = Metagame::new(database)?;
        let changes = Changes::new(database, config.minimum_client.as_deref(), seams.channel)?;
        let feed = config.consented.as_ref().map(|consented| {
            Feed::new(
                &consented.secret,
                &consented.reader_digest,
                Arc::new(accounts.clone()),
            )
        });
        let lists = Lists::new(
            database,
            lists::Using {
                catalog: catalog.clone(),
                social: social.clone(),
                moderation: moderation.clone(),
                notifications: notifications.clone(),
                changes: changes.clone(),
                feed: feed.clone(),
                flags: config.flags.clone(),
            },
        )?;
        let collection = Collection::new(database, catalog.clone())?;
        let trading = Trading::new(
            database,
            social.clone(),
            moderation.clone(),
            notifications.clone(),
        )?;
        let play = Play::new(database, notifications.clone(), feed)?;
        let events = Events::new(
            database,
            lists.clone(),
            social.clone(),
            moderation.clone(),
            notifications.clone(),
        )?;
        let overlays = Overlays::new(database, lists.clone(), play.clone())?;
        let models = Models::new(database, lists.clone(), seams.model)?;

        let wired = Arc::new(Wiring {
            user_data: vec![
                Arc::new(accounts.clone()),
                Arc::new(notifications.clone()),
                Arc::new(moderation.clone()),
                Arc::new(search.clone()),
                Arc::new(social.clone()),
                Arc::new(market.clone()),
                Arc::new(lists.clone()),
                Arc::new(collection.clone()),
                Arc::new(trading.clone()),
                Arc::new(play.clone()),
                Arc::new(events.clone()),
                Arc::new(overlays.clone()),
            ],
            moderated: vec![
                Arc::new(social.clone()),
                Arc::new(lists.clone()),
                Arc::new(trading.clone()),
                Arc::new(events.clone()),
            ],
            visible: vec![Arc::new(social.clone())],
            synced: vec![
                Arc::new(market.clone()),
                Arc::new(lists.clone()),
                Arc::new(collection.clone()),
                Arc::new(play.clone()),
            ],
            consents: Arc::new(ReadableByConsent(accounts.clone())),
        });
        accounts.wire_user_data(&wired.user_data);
        moderation.wire_moderated(&wired.moderated);
        social.wire_visible(&wired.visible);
        changes.wire(&wired.synced, wired.consents.clone());

        let relay = Database::connect(database, db::RELAY)
            .map_err(|error| format!("{}: {error}", db::RELAY))?;
        let origin = config.origin.origin().ascii_serialization().into();
        Ok(Self {
            accounts,
            catalog,
            notifications,
            moderation,
            search,
            social,
            market,
            metagame,
            lists,
            collection,
            trading,
            play,
            events,
            overlays,
            models,
            changes,
            relay,
            origin,
            budget: (config.read, config.write),
            _wired: wired,
        })
    }

    /// What hands every area's events to whoever acts on them.
    pub fn relay(&self) -> Relay {
        Relay::new(
            self.relay.clone(),
            PUBLISHERS.to_vec(),
            vec![Arc::new(self.search.clone())],
        )
    }

    /// Delete what has outlived its purpose in every area.
    pub async fn sweep(&self) -> Result<()> {
        self.accounts.sweep().await?;
        self.changes.sweep().await?;
        for (area, _) in areas() {
            limits::sweep(&self.relay, area).await?;
        }
        for area in REPLAYERS {
            riffle_service_idempotency::sweep(&self.relay, area).await?;
        }
        Ok(())
    }

    /// One area's routes behind the checks every area but accounts shares: a token is held
    /// to its scopes, and a signed-in caller to the area's budget. The accounts area takes
    /// no tokens at all, which it enforces itself.
    fn area(&self, name: &'static str, routes: OpenApiRouter, limiter: Limiter) -> OpenApiRouter {
        let (read, write) = self.budget;
        let routes = routes.layer(from_fn_with_state(
            Budget {
                limiter,
                read,
                write,
            },
            limits::enforce,
        ));
        let routes = if name == accounts::AREA {
            routes
        } else {
            routes.layer(from_fn_with_state(
                (self.accounts.clone(), name),
                accounts::token_scope,
            ))
        };
        OpenApiRouter::new().nest(&format!("/v1/{name}"), routes)
    }

    /// Sync's routes, under `/v1/sync`, held to the lists area's budget. Sync checks a
    /// token's scopes itself, since it carries the rows of more than one area.
    fn sync(&self) -> OpenApiRouter {
        let (read, write) = self.budget;
        let routes = self.changes.router().layer(from_fn_with_state(
            Budget {
                limiter: self.lists.limiter(),
                read,
                write,
            },
            limits::enforce,
        ));
        OpenApiRouter::new().nest("/v1/sync", routes)
    }

    /// Load a data release's datasets into the areas that serve them, the newest release
    /// when no version is named.
    pub async fn load_releases(
        &self,
        store: &dyn ObjectStore,
        version: Option<&str>,
    ) -> Result<Vec<Loaded>> {
        let mut loaded = self.catalog.load(store, version).await?;
        loaded.push(self.market.load(store, version).await?);
        loaded.push(self.metagame.load(store, version).await?);
        Ok(loaded)
    }

    /// Every area's own routes, with the limiter that holds a caller to its budget.
    fn served(&self) -> [(&'static str, OpenApiRouter, Limiter); 15] {
        [
            (
                accounts::AREA,
                self.accounts.router(),
                self.accounts.limiter(),
            ),
            (catalog::AREA, self.catalog.router(), self.catalog.limiter()),
            (
                notifications::AREA,
                self.notifications.router(),
                self.notifications.limiter(),
            ),
            (
                moderation::AREA,
                self.moderation.router(),
                self.moderation.limiter(),
            ),
            (search::AREA, self.search.router(), self.search.limiter()),
            (social::AREA, self.social.router(), self.social.limiter()),
            (market::AREA, self.market.router(), self.market.limiter()),
            (
                metagame::AREA,
                self.metagame.router(),
                self.metagame.limiter(),
            ),
            (lists::AREA, self.lists.router(), self.lists.limiter()),
            (
                collection::AREA,
                self.collection.router(),
                self.collection.limiter(),
            ),
            (trading::AREA, self.trading.router(), self.trading.limiter()),
            (play::AREA, self.play.router(), self.play.limiter()),
            (events::AREA, self.events.router(), self.events.limiter()),
            (
                overlays::AREA,
                self.overlays.router(),
                self.overlays.limiter(),
            ),
            (models::AREA, self.models.router(), self.models.limiter()),
        ]
    }

    /// The service's routes and the description generated from them.
    ///
    /// A request passes, in order: the request log, the check that it names its client, the
    /// check that a change was not sent by another site's page, the recognition of who it
    /// acts for, and then its area's own checks.
    pub fn router(&self) -> (Router, utoipa::openapi::OpenApi) {
        let own = OpenApiRouter::with_openapi(Description::openapi())
            .routes(routes!(health))
            .routes(routes!(ready))
            .with_state(self.clone());
        let (routes, mut description) = self
            .served()
            .into_iter()
            .fold(own, |routes, (name, area, limiter)| {
                routes.merge(self.area(name, area, limiter))
            })
            .merge(self.sync())
            .split_for_parts();
        problem::document(&mut description);

        let served = Arc::new(description.clone());
        let routes = routes
            .route(
                "/v1/openapi.json",
                get(move || std::future::ready(Json(served.clone()))),
            )
            .fallback(|| std::future::ready(Problem::not_found()))
            .layer(from_fn_with_state(
                self.accounts.clone(),
                accounts::authenticate,
            ))
            .layer(from_fn_with_state(
                self.origin.clone(),
                request::same_origin,
            ))
            .layer(from_fn(request::require_client_headers))
            .layer(from_fn(request::log));
        (routes, description)
    }
}

/// The description of the service's routes, as generated from the code that serves them.
pub fn description() -> utoipa::openapi::OpenApi {
    unconnected().router().1
}

/// Each area's own description, and sync's, before they are merged into one, in which two
/// schemas of one name would leave only one of them.
pub fn area_descriptions() -> Vec<(&'static str, utoipa::openapi::OpenApi)> {
    let service = unconnected();
    service
        .served()
        .into_iter()
        .map(|(name, routes, _)| (name, routes))
        .chain([("sync", service.changes.router())])
        .map(|(name, routes)| (name, routes.into_openapi()))
        .collect()
}

/// The service with a placeholder configuration, which builds without a database.
fn unconnected() -> Service {
    let config = Config::read(|name| {
        let value = match name.strip_prefix("RIFFLE_SERVICE_")? {
            "ORIGIN" => "https://riffle.invalid",
            "DATABASE_HOST" | "DATABASE_NAME" | "DATABASE_CREDENTIALS" | "MAIL_FROM" => "unused",
            "SMTP_URL" => "log",
            "ERASURE_LOG" => "memory:///",
            _ => return None,
        };
        Some(value.to_owned())
    })
    .expect("the placeholder configuration is complete");
    let seams = Seams::quiet(&config).expect("the log takes any mail and a store in memory opens");
    // Nothing connects until a request is served, and none is.
    let mut database = config.database.clone();
    database.credentials = db::Credentials::Shared(String::new());
    Service::build(&Config { database, ..config }, seams)
        .expect("the areas build without a database")
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Riffle service",
        description = "The service behind Riffle's apps and website. Every refusal is a problem document \
                       (`application/problem+json`) whose `code` is stable and whose `title` is for people. \
                       Every request must name its client in `User-Agent` and send `Accept`.",
    ),
    modifiers(&Credentials),
    tags(
        (name = "service", description = "Whether the service is up."),
        (name = "accounts", description = "Signing in, sessions, keys, consents, export, and erasure."),
        (name = "catalog", description = "The current data release, read-only."),
        (name = "notifications", description = "What a user is told, and where."),
        (name = "moderation", description = "Reports, blocks, the review queue, and takedowns."),
        (name = "search", description = "Searching the catalog and what people have made public."),
        (name = "social", description = "Profiles, follows, likes, comments, and groups."),
        (name = "market", description = "Prices and their history from the current release, and counts of price links followed."),
        (name = "metagame", description = "Events and their placed lists from the current release."),
        (name = "lists", description = "Lists and custom items shared by link, with a group, or with anyone; collaborators; suggestions; and the lists part of the consented feed."),
        (name = "collection", description = "Readable lots and their copies, and matching an imported file."),
        (name = "trading", description = "Trades offered between members of a group."),
        (name = "play", description = "Tables, invitations, drafts, results, rank readings, and the match-results part of the consented feed."),
        (name = "events", description = "Events a group runs: registration, submitted lists, rounds, results, standings, and judge calls."),
        (name = "overlays", description = "Pages a streamer adds to a broadcast, read with a token of their own."),
        (name = "models", description = "A language model that proposes searches the core checks."),
        (name = "sync", description = "What a person's devices save, sent, pulled, and checked."),
    )
)]
struct Description;

/// Whether a user lets the service read a kind of row they sync, as their consents say.
struct ReadableByConsent(Accounts);

#[async_trait::async_trait]
impl Consents for ReadableByConsent {
    async fn readable(&self, user: UserId, entity: &str) -> Result<bool> {
        self.0
            .has_consent(user, &format!("server_readable:{entity}"))
            .await
    }
}

/// The two ways a request says who it acts for.
struct Credentials;

impl Modify for Credentials {
    fn modify(&self, description: &mut utoipa::openapi::OpenApi) {
        let components = description.components.get_or_insert_default();
        let cookie = ApiKeyValue::with_description(
            accounts::SESSION_COOKIE,
            "A browser's session, set by signing in and never readable by a page.",
        );
        components.add_security_scheme("session", SecurityScheme::ApiKey(ApiKey::Cookie(cookie)));
        let bearer = HttpBuilder::new()
            .scheme(HttpAuthScheme::Bearer)
            .description(Some(
                "A device's access token, or a personal token, which is held to its scopes and is \
                 refused by the accounts area.",
            ))
            .build();
        components.add_security_scheme("bearer", SecurityScheme::Http(bearer));
    }
}

/// What the health and readiness routes answer.
#[derive(Debug, Serialize, ToSchema)]
struct Status {
    /// `ok`.
    status: &'static str,
}

const OK: Status = Status { status: "ok" };

/// Whether the service is up. It answers without touching the database, so it says only
/// that the program is running and reachable; an outside prober calls it.
#[utoipa::path(get, path = "/v1/health", tag = "service", responses((status = 200, body = Status)))]
async fn health() -> Json<Status> {
    Json(OK)
}

/// Whether the service can do its work: the database answers and a release is loaded.
#[utoipa::path(get, path = "/v1/ready", tag = "service", responses((status = 200, body = Status)))]
async fn ready(State(service): State<Service>) -> Result<Json<Status>> {
    let waiting = |what: &str| {
        Problem::unavailable("service.not_ready", "The service is not ready yet.")
            .with("waiting_for", what)
    };
    let answered = tokio::time::timeout(Duration::from_secs(2), service.catalog.current()).await;
    match answered {
        Ok(Ok(Some(_))) => Ok(Json(OK)),
        Ok(Ok(None)) => Err(waiting("release")),
        Ok(Err(_)) | Err(_) => Err(waiting("database")),
    }
}
