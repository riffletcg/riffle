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

use axum::extract::{DefaultBodyLimit, State};
use axum::middleware::{from_fn, from_fn_with_state};
use axum::routing::get;
use axum::{Json, Router};
use object_store::ObjectStore;
use riffle_service_accounts::{self as accounts, Accounts, ProfilePages, Profiles};
use riffle_service_catalog::{self as catalog, Catalog};
use riffle_service_changes::{Changes, Consents, Members, Synced};
use riffle_service_channel::Channel;
use riffle_service_collection::{self as collection, Collection};
use riffle_service_compat::{Compat, Live};
use riffle_service_consented::Feed;
use riffle_service_events::{self as events, Events};
use riffle_service_flags::{Flag, PUBLIC_CONTENT};
use riffle_service_idempotency as idempotency;
use riffle_service_kernel::contract::{self, Access};
use riffle_service_kernel::db::{self, Database};
use riffle_service_kernel::request::Proxies;
use riffle_service_kernel::{
    Moderated, Problem, Result, UserData, UserId, Visible, edge, problem, request,
};
use riffle_service_limits::{self as limits, Budget, Limiter};
use riffle_service_lists::{self as lists, Lists};
use riffle_service_mail::Mailer;
use riffle_service_market::{self as market, Market};
use riffle_service_mcp::Mcp;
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
use riffle_service_releases::{Bucket, Loaded};
use riffle_service_search::{self as search, Search};
use riffle_service_social::{self as social, Social};
use riffle_service_store::{self as store, Store};
use riffle_service_trading::{self as trading, Trading};
use serde::Serialize;
use sqlx::migrate::Migrator;
use url::Url;
use utoipa::openapi::Server;
use utoipa::openapi::security::{ApiKey, ApiKeyValue, HttpAuthScheme, HttpBuilder, SecurityScheme};
use utoipa::{IntoParams, Modify, OpenApi, ToSchema};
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
pub fn areas() -> [(&'static str, &'static Migrator); 16] {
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
        (store::AREA, &store::MIGRATIONS),
        (trading::AREA, &trading::MIGRATIONS),
        (play::AREA, &play::MIGRATIONS),
        (events::AREA, &events::MIGRATIONS),
        (overlays::AREA, &overlays::MIGRATIONS),
        (models::AREA, &models::MIGRATIONS),
    ]
}

/// The areas that write events for the relay to deliver. An area joins once its migrations
/// install an outbox, since the relay reads each one listed.
pub const PUBLISHERS: &[&str] = &[
    accounts::AREA,
    moderation::AREA,
    social::AREA,
    market::AREA,
    lists::AREA,
    collection::AREA,
    play::AREA,
    overlays::AREA,
    events::AREA,
    trading::AREA,
    store::AREA,
];

/// The version of the API's contract, not of this program. It follows semantic versioning by
/// what clients see, and within `/v1` it changes only by additions.
pub const API_VERSION: &str = "1.0.0";

/// The most bytes a request's body may hold: a form a person filled in, or an imported file
/// of up to five thousand rows.
pub const BODY_MOST: usize = 1 << 20;

/// The most bytes one push to sync may hold, which carries many sealed rows at once.
pub const SYNC_BODY_MOST: usize = 16 << 20;

/// Every feature flag, so that the audit can fail on one kept too long (ADR 0044).
pub const FLAGS: &[&Flag] = &[&social::COMMENTS, &PUBLIC_CONTENT];

/// The security scheme of the platform's token for the consented feed.
const FEED_SCHEME: &str = "feed";

/// Every operation anyone may call signed out, by its id. Every other operation needs someone
/// signed in, but for the consented feed's in [`FEED`]. A test sends each operation signed
/// out and fails when this list and what the routes do disagree, so a route open to anyone
/// is always named here, where it is reviewed.
const OPEN: &[&str] = &[
    "service_health",
    "service_ready",
    "accounts_request_link",
    "accounts_redeem_link",
    "accounts_start_authentication",
    "accounts_finish_authentication",
    "accounts_refresh_session",
    "accounts_paid",
    "accounts_register_client",
    "accounts_issue_token",
    "accounts_revoke_app_token",
    "accounts_list_sources",
    "catalog_read_release",
    "catalog_list_games",
    "catalog_list_sets",
    "catalog_read_item",
    "catalog_list_printings",
    "compat_pokemontcg_cards",
    "compat_pokemontcg_card",
    "compat_pokemontcg_sets",
    "compat_pokemontcg_set",
    "compat_pokemontcg_types",
    "compat_pokemontcg_subtypes",
    "compat_pokemontcg_supertypes",
    "compat_pokemontcg_rarities",
    "compat_scryfall_search",
    "compat_scryfall_named",
    "compat_scryfall_card",
    "compat_scryfall_collector",
    "compat_scryfall_collector_in",
    "compat_ygoprodeck_cardinfo",
    "lists_read_item",
    "lists_list_public",
    "lists_read_shared",
    "lists_read_linked",
    "market_read_prices",
    "market_read_history",
    "market_read_histories",
    "market_count",
    "metagame_list_events",
    "metagame_read_event",
    "metagame_read_list",
    "metagame_read_player",
    "moderation_file_takedown",
    "moderation_read_wait",
    "models_read_provider",
    "notifications_push_key",
    "overlays_live",
    "search_search_items",
    "search_search_public",
    "social_read_likes",
    "social_list_comments",
    "social_read_profile",
    "store_read_page",
    "store_read_stock",
    "store_read_buylist",
    "store_search",
];

/// The paths an outside app's own page sends to with no cookie: OAuth's token, revocation, and
/// client registration endpoints. Their answers are readable by any page; the well-known
/// documents are reads, which any page may make already.
const CROSS_SITE: &[&str] = &[
    "/v1/accounts/oauth/token",
    "/v1/accounts/oauth/revocation",
    "/v1/accounts/oauth/clients",
];

/// The consented feed's operations, which only the platform's own token may call.
const FEED: &[&str] = &["lists_consented_feed", "play_consented_feed"];

/// Who may call an operation, by its id.
pub fn access(operation: &str) -> Access {
    if OPEN.contains(&operation) {
        Access::Anyone
    } else if FEED.contains(&operation) {
        Access::Holder(FEED_SCHEME)
    } else {
        Access::SignedIn
    }
}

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
    /// What reads a handle's profile page at its source. With none, claims are not verified.
    pub profiles: Option<Arc<dyn Profiles>>,
}

impl Seams {
    /// The seams a running service uses: those of [`Seams::quiet`], live updates heard from
    /// the database, and push messages, webhooks, and the profile pages of handles' sources
    /// carried and read over the web.
    pub async fn configured(config: &Config) -> std::result::Result<Self, String> {
        let listener = db::runtime_role(notifications::AREA);
        let channel = Channel::listen(&config.database, &listener)
            .await
            .map_err(|error| format!("live updates cannot be heard as {listener}: {error}"))?;
        Ok(Self {
            channel: Some(channel),
            outside: Some(Arc::new(notifications::outside::Web::new(
                &config.database,
                &format!("mailto:{}", config.support_email),
            )?)),
            profiles: Some(Arc::new(ProfilePages::new()?)),
            ..Self::quiet(config)?
        })
    }

    /// The seams of a copy that serves nobody live: mail and the erasure log as configured,
    /// and no live updates, carrier for push or webhooks, classifier, payment provider,
    /// model, or reader of profile pages.
    pub fn quiet(config: &Config) -> std::result::Result<Self, String> {
        Ok(Self {
            mailer: config.mailer()?,
            erasure_log: config.erasure_log.open()?,
            outside: None,
            classifier: Arc::new(NoClassifier),
            channel: None,
            payments: None,
            model: None,
            profiles: None,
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
    pub store: Store,
    pub trading: Trading,
    pub play: Play,
    pub events: Events,
    pub overlays: Overlays,
    pub models: Models,
    pub changes: Changes,
    compat: Compat,
    relay: Database,
    origin: Arc<str>,
    public_url: Url,
    proxies: Arc<Proxies>,
    limits: Limits,
    _wired: Arc<Wiring>,
}

/// The rate limits every area's routes are held to, as configured.
#[derive(Clone, Copy)]
struct Limits {
    read: limits::Limit,
    write: limits::Limit,
    anonymous: limits::Limit,
    listing: limits::Limit,
}

/// What the areas are handed of each other, kept alive here for as long as the service is.
struct Wiring {
    user_data: Vec<Arc<dyn UserData>>,
    moderated: Vec<Arc<dyn Moderated>>,
    visible: Vec<Arc<dyn Visible>>,
    synced: Vec<Arc<dyn Synced>>,
    consents: Arc<dyn Consents>,
    members: Arc<dyn Members>,
}

impl Service {
    /// Build every area in the order they depend on each other. Nothing connects to the
    /// database until it is first used.
    pub fn build(config: &Config, seams: Seams) -> std::result::Result<Self, String> {
        let database = &config.database;
        let accounts = Accounts::new(
            database,
            accounts::Settings {
                api: config.public_url.clone(),
                model_provider: seams
                    .model
                    .as_ref()
                    .map(|model| model.provider().to_owned()),
                ..accounts::Settings::at(config.origin.clone())
            },
            seams.mailer.clone(),
            seams.erasure_log,
            seams.payments,
            seams.profiles,
        )?;
        let catalog = Catalog::new(database)?;
        let notifications = Notifications::new(
            database,
            accounts.clone(),
            seams.mailer.clone(),
            seams.outside,
            seams.channel.clone(),
        )?;
        let moderation = Moderation::new(
            database,
            config.moderation.clone(),
            accounts.clone(),
            seams.classifier,
            seams.mailer,
        )?;
        let search = Search::new(
            database,
            catalog.clone(),
            moderation.clone(),
            config.flags.clone(),
        )?;
        let social = Social::new(database, moderation.clone(), config.flags.clone())?;
        let market = Market::new(database, notifications.clone())?;
        let metagame = Metagame::new(
            database,
            accounts.clone(),
            moderation.clone(),
            social.clone(),
        )?;
        let changes = Changes::new(
            database,
            config.minimum_client.as_deref(),
            seams.channel.clone(),
        )?;
        let compat = Compat::new(
            Arc::new(Live {
                catalog: catalog.clone(),
                market: market.clone(),
            }),
            &config.public_url,
        );
        changes.hold_spaces_to(config.space_quota);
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
                changes: changes.clone(),
                feed: feed.clone(),
                flags: config.flags.clone(),
            },
        )?;
        let collection = Collection::new(database, catalog.clone())?;
        let store = Store::new(
            database,
            accounts.clone(),
            market.clone(),
            moderation.clone(),
        )?;
        let trading = Trading::new(database, social.clone(), moderation.clone())?;
        let play = Play::new(database, feed)?;
        let events = Events::new(
            database,
            accounts.clone(),
            lists.clone(),
            social.clone(),
            moderation.clone(),
            seams.channel,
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
                Arc::new(store.clone()),
                Arc::new(trading.clone()),
                Arc::new(play.clone()),
                Arc::new(events.clone()),
                Arc::new(overlays.clone()),
            ],
            moderated: vec![
                Arc::new(social.clone()),
                Arc::new(lists.clone()),
                Arc::new(store.clone()),
                Arc::new(trading.clone()),
                Arc::new(events.clone()),
            ],
            visible: vec![Arc::new(social.clone()), Arc::new(events.clone())],
            synced: vec![
                Arc::new(market.clone()),
                Arc::new(lists.clone()),
                Arc::new(collection.clone()),
                Arc::new(play.clone()),
            ],
            consents: Arc::new(ReadableByConsent(accounts.clone())),
            members: Arc::new(store.clone()),
        });
        accounts.wire_user_data(&wired.user_data);
        moderation.wire_moderated(&wired.moderated);
        social.wire_visible(&wired.visible);
        changes.wire(&wired.synced, wired.consents.clone(), wired.members.clone());
        market.wire_consents(wired.consents.clone());
        models.wire_consents(wired.consents.clone());
        accounts.wire_private_sets(
            &wired
                .synced
                .iter()
                .map(|area| (area.area(), area.entities()))
                .collect::<Vec<_>>(),
        );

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
            store,
            trading,
            play,
            events,
            overlays,
            models,
            changes,
            compat,
            relay,
            origin,
            public_url: config.public_url.clone(),
            proxies: Arc::new(config.trusted_proxies.clone()),
            limits: Limits {
                read: config.read,
                write: config.write,
                anonymous: config.anonymous,
                listing: config.listing,
            },
            _wired: wired,
        })
    }

    /// What hands every area's events to whoever acts on them.
    pub fn relay(&self) -> Relay {
        Relay::new(
            self.relay.clone(),
            PUBLISHERS.to_vec(),
            vec![
                Arc::new(self.search.clone()),
                Arc::new(self.notifications.clone()),
                Arc::new(self.moderation.clone()),
                Arc::new(self.changes.clone()),
                Arc::new(self.lists.clone()),
                Arc::new(self.play.clone()),
            ],
        )
    }

    /// Delete what has outlived its purpose in every area, and show again each text whose
    /// counter-notice's day has come.
    pub async fn sweep(&self) -> Result<()> {
        self.accounts.sweep().await?;
        self.moderation.sweep().await?;
        self.notifications.sweep().await?;
        self.changes.sweep().await?;
        for (area, _) in areas() {
            limits::sweep(&self.relay, area).await?;
            idempotency::sweep(&self.relay, area).await?;
        }
        Ok(())
    }

    /// The limits an area's routes are held to, counted by the area's own limiter.
    fn budget(&self, limiter: Limiter) -> Budget {
        let Limits {
            read,
            write,
            anonymous,
            listing,
        } = self.limits;
        Budget {
            limiter,
            read,
            write,
            anonymous,
            listing,
        }
    }

    /// One area's routes behind the checks every area but accounts shares: a token is held
    /// to its scopes, and every caller to the area's budget. The accounts area takes no
    /// tokens at all, which it enforces itself.
    fn area(&self, name: &'static str, routes: OpenApiRouter, limiter: Limiter) -> OpenApiRouter {
        let routes = routes.layer(from_fn_with_state(self.budget(limiter), limits::enforce));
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

    /// The compatibility adapters, under `/compat`, held as the catalog's routes are: to
    /// the catalog's budget, and a token to the scope that reads the catalog.
    fn compat(&self) -> OpenApiRouter {
        self.compat
            .router(self.budget(self.catalog.limiter()))
            .layer(from_fn_with_state(
                (self.accounts.clone(), catalog::AREA),
                accounts::token_scope,
            ))
    }

    /// Sync's routes, under `/v1/sync`, held to the lists area's budget and to a larger body
    /// than the rest. Sync checks a token's scopes itself, since it carries the rows of more
    /// than one area.
    fn sync(&self) -> OpenApiRouter {
        let routes = self
            .changes
            .router()
            .layer(DefaultBodyLimit::max(SYNC_BODY_MOST))
            .layer(from_fn_with_state(
                self.budget(self.lists.limiter()),
                limits::enforce,
            ));
        OpenApiRouter::new().nest("/v1/sync", routes)
    }

    /// Load a data release's public datasets into the areas that serve them, the newest
    /// release when no version is named.
    pub async fn load_releases(
        &self,
        bucket: &Bucket,
        version: Option<&str>,
    ) -> Result<Vec<Loaded>> {
        let mut loaded = self.catalog.load(bucket, version).await?;
        loaded.push(self.market.load(bucket, version).await?);
        loaded.push(self.metagame.load(bucket, version).await?);
        Ok(loaded)
    }

    /// Every area's own routes, with the limiter that holds a caller to its budget.
    fn served(&self) -> [(&'static str, OpenApiRouter, Limiter); 16] {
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
            (store::AREA, self.store.router(), self.store.limiter()),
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
    /// A request passes, in order: its id and its client's address; the request log; the
    /// headers every response carries, and the answer to a browser's preflight; the answer
    /// to a panic; its time budget; the check that it names its client; the check that a
    /// change was not sent by another site's page; the recognition of who it acts for; its
    /// body's budget; and then its area's own checks.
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
            .merge(self.compat())
            .split_for_parts();
        self.describe(&mut description);
        let mcp = Mcp::new(&description, routes.clone(), self.accounts.clone())
            .expect("every agent tool is one of the operations the API describes");

        let served = Arc::new(description.clone());
        let routes = routes
            .route(
                "/v1/openapi.json",
                get(move || std::future::ready(Json(served.clone()))),
            )
            .merge(mcp.router(self.budget(self.catalog.limiter())))
            .merge(self.accounts.well_known())
            .fallback(|| std::future::ready(Problem::not_found()))
            .layer(DefaultBodyLimit::max(BODY_MOST))
            .layer(from_fn_with_state(
                self.accounts.clone(),
                accounts::authenticate,
            ))
            .layer(from_fn_with_state(
                self.origin.clone(),
                request::same_origin,
            ))
            .layer(from_fn(request::require_client_headers))
            .layer(from_fn_with_state(edge::TIME_MOST, edge::time_limit))
            .layer(from_fn(edge::catch_panic))
            .layer(from_fn_with_state(
                edge::CrossSite(CROSS_SITE),
                edge::protect,
            ))
            .layer(from_fn_with_state(
                riffle_service_telemetry::Requests::default(),
                riffle_service_telemetry::trace,
            ))
            .layer(from_fn(request::log))
            .layer(from_fn_with_state(self.proxies.clone(), edge::identify));
        (routes, description)
    }

    /// Complete the description with what every operation shares: refusals as problem
    /// documents, names that are unique, who may call each, the headers and parameters every
    /// route has, each budget, the API's version, and where it is served.
    fn describe(&self, description: &mut utoipa::openapi::OpenApi) {
        problem::document(description);
        contract::name_operations(description);
        contract::secure(description, access);
        contract::describe_headers(description, |area| area != "service");
        contract::share_parameter(description, contract::reserved_key(), true);
        for key in idempotency::Key::into_params(|| None) {
            contract::share_parameter(description, key, false);
        }
        contract::describe_budgets(description, edge::TIME_MOST.as_secs(), |path| {
            if path.starts_with("/v1/sync/") {
                SYNC_BODY_MOST
            } else {
                BODY_MOST
            }
        });
        description.info.version = API_VERSION.to_owned();
        let served = self.public_url.as_str().trim_end_matches('/');
        description.servers = Some(vec![Server::new(served)]);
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
            "DATABASE_HOST" | "DATABASE_NAME" | "DATABASE_CREDENTIALS" => "unused",
            "ERASURE_LOG" => "memory:///",
            _ => return None,
        };
        Some(value.to_owned())
    })
    .expect("the placeholder configuration is complete");
    let seams = Seams::quiet(&config).expect("no mail is sent and a store in memory opens");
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
                       (`application/problem+json`) whose `code` is stable and whose `title` is for people, \
                       and every answer names its request in `X-Request-Id`. Every request must name its \
                       client in `User-Agent` and send `Accept`. Each operation's `x-riffle-budget` gives the \
                       seconds it may take and the most bytes its body may hold; rate limits are advertised \
                       in the `RateLimit-*` headers. A write that takes an `Idempotency-Key` may be sent again \
                       safely with the same key.",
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
        (name = "compat", description = "The current release in the shapes of the pokemontcg.io, Scryfall, and YGOPRODeck APIs, for programs written against them."),
        (name = "store", description = "A store's page and staff, the stock it publishes, the stores that have a card, and its buylist priced from the market."),
        (name = "trading", description = "Trades offered between members of a group."),
        (name = "play", description = "Tables, invitations, drafts, results, rank readings, and the match-results part of the consented feed."),
        (name = "events", description = "Events a group runs: registration, submitted lists, rounds, results, standings, and judge calls, followed live from the event's stream."),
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

/// The ways a request says who it acts for, or that it is the platform reading the feed.
struct Credentials;

impl Modify for Credentials {
    fn modify(&self, description: &mut utoipa::openapi::OpenApi) {
        let components = description.components.get_or_insert_default();
        let cookie = ApiKeyValue::with_description(
            accounts::SESSION_COOKIE,
            "A browser's session, set by signing in and never readable by a page.",
        );
        components.add_security_scheme(
            contract::SESSION,
            SecurityScheme::ApiKey(ApiKey::Cookie(cookie)),
        );
        let bearer = HttpBuilder::new()
            .scheme(HttpAuthScheme::Bearer)
            .description(Some(
                "A device's access token, or a personal token, which is held to its scopes and is \
                 refused by the accounts area.",
            ))
            .build();
        components.add_security_scheme(contract::BEARER, SecurityScheme::Http(bearer));
        let feed = HttpBuilder::new()
            .scheme(HttpAuthScheme::Bearer)
            .description(Some(
                "The platform's own token for the consented feed, which acts for nobody.",
            ))
            .build();
        components.add_security_scheme(FEED_SCHEME, SecurityScheme::Http(feed));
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
