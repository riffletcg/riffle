//! What the tests share: a service over a scratch database, and the words to call it with.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, Response, StatusCode, header};
use http_body_util::BodyExt;
use object_store::memory::InMemory;
use riffle_service::config::{Consented, Mail, StoreAddress};
use riffle_service::{Config, Seams, Service, areas};
use riffle_service_accounts::Profiles;
use riffle_service_channel::Channel;
use riffle_service_flags::Flags;
use riffle_service_kernel::db::{self, Database};
use riffle_service_kernel::{Result, UserId, secret};
use riffle_service_limits::Limit;
use riffle_service_mail::{Mailer, Off, Recorder};
use riffle_service_models::{Asked, Model};
use riffle_service_moderation::trust::Classifier;
use riffle_service_notifications::outside::Outside;
use riffle_service_payments::StandIn;
use riffle_service_testing::{TestDatabase, database, slot};
use serde_json::{Value, json};
use sqlx::AssertSqlSafe;
use tokio::sync::{OnceCell, OwnedSemaphorePermit};
use tower::ServiceExt;
use url::Url;
use uuid::Uuid;

/// The website the service under test believes it serves.
pub const ORIGIN: &str = "https://riffle.test";

/// The peer every request comes from: the tunnel's end, which the service under test trusts
/// to name each visitor's address.
pub const TUNNEL: SocketAddr = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 7844);

/// A text the stand-in classifier scores as certain to need a person's look.
pub const FLAGGED: &str = "classifier-flagged";

/// A word the service under test holds any text for.
pub const HELD_WORD: &str = "heldword";

/// The token the platform reads the consented feed with.
pub const FEED_READER: &str = "rff-test-reader";

/// Scores a text by whether it carries the marker, so a test decides the verdict.
struct Marker;

#[async_trait::async_trait]
impl Classifier for Marker {
    async fn score(&self, text: &str) -> f32 {
        if text.contains(FLAGGED) { 1.0 } else { 0.0 }
    }
}

/// Records what would have been pushed or posted, and sends nothing.
#[derive(Default)]
pub struct Carried {
    pub pushes: Mutex<Vec<(String, String)>>,
    pub posts: Mutex<Vec<(Url, String, String)>>,
}

#[async_trait::async_trait]
impl Outside for Carried {
    async fn push(&self, token: &str, kind: &str, _summary: &str) -> Result<()> {
        self.pushes
            .lock()
            .unwrap()
            .push((token.to_owned(), kind.to_owned()));
        Ok(())
    }

    async fn post(&self, url: &Url, signature: &str, body: &str) -> Result<()> {
        self.posts
            .lock()
            .unwrap()
            .push((url.clone(), signature.to_owned(), body.to_owned()));
        Ok(())
    }
}

/// Proposes the words it is asked as the search, and records the lists it was given.
#[derive(Default)]
pub struct Parrot {
    pub given: Mutex<Vec<Vec<String>>>,
}

#[async_trait::async_trait]
impl Model for Parrot {
    fn provider(&self) -> &str {
        "Parrot Models"
    }

    async fn propose(&self, asked: &Asked) -> Result<String> {
        let names = asked.lists.iter().map(|list| list.name.clone()).collect();
        self.given.lock().unwrap().push(names);
        Ok(asked.words.clone())
    }
}

/// Profile pages at sources, by address, which a test writes and the service reads to verify
/// a claim of a handle.
#[derive(Default)]
pub struct Pages {
    written: Mutex<HashMap<String, String>>,
}

impl Pages {
    /// Write the page at an address.
    pub fn write(&self, url: &str, text: &str) {
        self.written
            .lock()
            .unwrap()
            .insert(url.to_owned(), text.to_owned());
    }
}

#[async_trait::async_trait]
impl Profiles for Pages {
    async fn page(&self, url: &url::Url) -> Result<String> {
        Ok(self
            .written
            .lock()
            .unwrap()
            .get(url.as_str())
            .cloned()
            .unwrap_or_default())
    }
}

/// A service over a scratch database, with everything it would reach outside recorded.
pub struct Harness {
    pub service: Service,
    pub routes: Router,
    pub mail: Arc<Recorder>,
    pub erasure_log: Arc<InMemory>,
    pub carried: Arc<Carried>,
    pub payments: Arc<StandIn>,
    pub model: Arc<Parrot>,
    pub pages: Arc<Pages>,
    pub database: TestDatabase,
    _slot: OwnedSemaphorePermit,
}

/// Make and migrate a scratch database named for this test binary and the given part, so
/// two binaries running at once never share one.
async fn migrated(part: &str) -> Option<TestDatabase> {
    let names: Vec<&str> = areas().iter().map(|(area, _)| *area).collect();
    let scratch = database(&format!("{}_{part}", env!("CARGO_CRATE_NAME")), &names).await?;
    for (area, migrations) in areas() {
        db::migrate(&scratch.settings, area, migrations)
            .await
            .expect("an area's migrations run");
    }
    Some(scratch)
}

impl Harness {
    /// The service over the database most tests share. Each test makes its own people, so
    /// one test's rows are out of another's reach, which the service itself guarantees.
    pub async fn start() -> Option<Self> {
        Self::with(|_| {}).await
    }

    /// The same, with the configuration changed.
    pub async fn with(change: impl FnOnce(&mut Config)) -> Option<Self> {
        Self::shared(change, true).await
    }

    /// The same, with no model provider configured.
    pub async fn without_model() -> Option<Self> {
        Self::shared(|_| {}, false).await
    }

    async fn shared(change: impl FnOnce(&mut Config), modelled: bool) -> Option<Self> {
        static SHARED: OnceCell<Option<TestDatabase>> = OnceCell::const_new();
        let slot = slot().await;
        let scratch = SHARED.get_or_init(|| migrated("shared")).await.clone()?;
        Some(Self::over(scratch, slot, change, modelled).await)
    }

    /// The service over a database of its own, for a test that needs to see it empty or
    /// changes what every user sees.
    pub async fn alone(name: &str) -> Option<Self> {
        Self::alone_with(name, |_| {}).await
    }

    /// The same, with the configuration changed.
    pub async fn alone_with(name: &str, change: impl FnOnce(&mut Config)) -> Option<Self> {
        let slot = slot().await;
        Some(Self::over(migrated(name).await?, slot, change, true).await)
    }

    /// A service with its configuration changed over the same database, for a test that makes
    /// its people first with what a sign-up needs.
    pub async fn reopened(self, change: impl FnOnce(&mut Config)) -> Self {
        Self::over(self.database, self._slot, change, true).await
    }

    async fn over(
        scratch: TestDatabase,
        slot: OwnedSemaphorePermit,
        change: impl FnOnce(&mut Config),
        modelled: bool,
    ) -> Self {
        let mut config = Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            origin: ORIGIN.parse().unwrap(),
            public_url: ORIGIN.parse().unwrap(),
            trusted_proxies: TUNNEL.ip().to_string().parse().unwrap(),
            database: scratch.settings.clone(),
            mail: Mail::Log,
            support_email: "support@riffle.test".to_owned(),
            erasure_log: StoreAddress {
                url: "memory:///".parse().unwrap(),
                options: Vec::new(),
            },
            releases: None,
            private_releases: None,
            flags: Flags::on([
                riffle_service_social::COMMENTS.name,
                riffle_service_flags::PUBLIC_CONTENT.name,
            ]),
            moderation: riffle_service_moderation::Settings {
                held_words: vec![HELD_WORD.to_owned()],
                ..Default::default()
            },
            read: Limit::per_minute("read", 600),
            write: Limit::per_minute("write", 120),
            anonymous: Limit::per_minute("anonymous", 1200),
            listing: Limit::per_minute("listing", 60),
            minimum_client: None,
            space_quota: riffle_service_changes::SPACE_QUOTA,
            consented: Some(Consented {
                secret: b"feed-secret".to_vec(),
                reader_digest: secret::digest(FEED_READER),
            }),
        };
        change(&mut config);
        let (mail, erasure_log, carried, payments, model, pages) = (
            Arc::new(Recorder::default()),
            Arc::new(InMemory::new()),
            Arc::new(Carried::default()),
            Arc::new(StandIn::new("payments-secret")),
            Arc::new(Parrot::default()),
            Arc::new(Pages::default()),
        );
        let listener = db::runtime_role(riffle_service_notifications::AREA);
        // A copy with no mail provider sends nothing; any other records what it would send.
        let mailer: Arc<dyn Mailer> = match config.mail {
            Mail::Off => Arc::new(Off),
            _ => mail.clone(),
        };
        let seams = Seams {
            mailer,
            erasure_log: erasure_log.clone(),
            outside: Some(carried.clone()),
            classifier: Arc::new(Marker),
            channel: Some(
                Channel::listen(&config.database, &listener)
                    .await
                    .expect("live updates are heard"),
            ),
            payments: Some(payments.clone()),
            model: modelled.then(|| model.clone() as Arc<dyn Model>),
            profiles: Some(pages.clone()),
        };
        let service = Service::build(&config, seams).expect("the service builds");
        let (routes, _) = service.router();
        Self {
            service,
            routes,
            mail,
            erasure_log,
            carried,
            payments,
            model,
            pages,
            database: scratch,
            _slot: slot,
        }
    }

    /// Send a request, as the tunnel's end on this host passes it on, and read the whole reply.
    pub async fn send(&self, call: Call) -> Reply {
        let (parts, body) = self.open(call).await.into_parts();
        let bytes = body
            .collect()
            .await
            .expect("a reply's body can be read")
            .to_bytes();
        let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Reply {
            status: parts.status,
            headers: parts.headers,
            body,
        }
    }

    /// Send a request the same way, and take its reply as it comes, as a stream's is read.
    pub async fn open(&self, call: Call) -> Response<Body> {
        let mut request = Request::builder()
            .method(call.method)
            .uri(&call.path)
            .extension(ConnectInfo(TUNNEL));
        for (name, value) in &call.headers {
            request = request.header(name, value);
        }
        let body = match call.body {
            Some((content_type, bytes)) => {
                request = request.header(header::CONTENT_TYPE, content_type);
                Body::from(bytes)
            }
            None => Body::empty(),
        };
        self.routes
            .clone()
            .oneshot(request.body(body).unwrap())
            .await
            .unwrap()
    }

    /// The link most recently emailed to an address, as the token it carries.
    pub fn emailed_token(&self, email: &str) -> String {
        let message = self.mail.last_to(email).expect("a link was emailed");
        let link = message
            .text
            .split_whitespace()
            .find(|word| word.starts_with(ORIGIN))
            .expect("the mail has a link");
        let link: Url = link.parse().expect("the link is an address");
        link.query_pairs()
            .find(|(name, _)| name == "token")
            .expect("the link carries a token")
            .1
            .into_owned()
    }

    /// Make an account through the emailed link, in a browser, and stay signed in.
    pub async fn person(&self) -> Person {
        let mut person = Person::new();
        let asked = self
            .send(person.anonymous(post(
                "/v1/accounts/email-links",
                json!({ "email": person.email }),
            )))
            .await;
        assert_eq!(asked.status, StatusCode::ACCEPTED, "{:?}", asked.body);
        let binder = asked
            .cookie(riffle_service_accounts::LINK_COOKIE)
            .expect("a browser is bound to its link");
        let redeem = post(
            "/v1/accounts/email-links/redeem",
            json!({ "token": self.emailed_token(&person.email), "age": 30 }),
        )
        .header(
            "cookie",
            &format!("{}={binder}", riffle_service_accounts::LINK_COOKIE),
        );
        let started = self.send(person.anonymous(redeem)).await;
        assert_eq!(started.status, StatusCode::OK, "{:?}", started.body);
        person.user = serde_json::from_value(started.body["user_id"].clone())
            .expect("signing in names the user");
        person.session = started
            .cookie(riffle_service_accounts::SESSION_COOKIE)
            .expect("a browser gets a session");
        person
    }

    /// A person who may use the staff routes: their account is marked as staff, and their
    /// session as one a passkey opened, which no test can do through a browser.
    pub async fn staff(&self) -> Person {
        let person = self.person().await;
        assert!(
            self.service
                .accounts
                .set_staff(&person.email, true)
                .await
                .expect("staff can be granted")
        );
        let mut admin = self.database.admin().await;
        sqlx::query("UPDATE accounts.sessions SET method = 'passkey' WHERE user_id = $1")
            .bind(person.user.0)
            .execute(&mut admin)
            .await
            .expect("a session's method can be set by the database's owner");
        person
    }

    /// Hand every waiting event to whoever acts on it. The tests share the outboxes, and
    /// another test's relay may be holding one of this test's events for a moment, so this
    /// waits, for up to five seconds, until every event that was waiting has gone.
    pub async fn deliver(&self) {
        let waiting = riffle_service::PUBLISHERS
            .iter()
            .map(|area| format!("SELECT event_id FROM {area}.outbox"))
            .collect::<Vec<_>>()
            .join(" UNION ALL ");
        let mut admin = self.database.admin().await;
        let events: Vec<Uuid> = sqlx::query_scalar(AssertSqlSafe(waiting.clone()))
            .fetch_all(&mut admin)
            .await
            .expect("the outboxes are readable");
        let left = format!("SELECT count(*) FROM ({waiting}) AS waiting WHERE event_id = ANY($1)");
        let relay = self.service.relay();
        for _v in 0..100 {
            while relay.deliver().await.expect("the relay reads the outboxes") > 0 {}
            let still: i64 = sqlx::query_scalar(AssertSqlSafe(left.clone()))
                .bind(&events)
                .fetch_one(&mut admin)
                .await
                .expect("the outboxes are readable");
            if still == 0 {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// The database as one of the service's roles, for a test that tries what the service
    /// itself never would.
    pub fn role(&self, role: &str) -> Database {
        Database::connect(&self.database.settings, role).expect("a role's settings are usable")
    }
}

/// Someone using the service from a browser, at an address of their own.
pub struct Person {
    pub email: String,
    pub user: UserId,
    pub session: String,
    address: String,
}

impl Person {
    fn new() -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(1);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        Self {
            email: format!("person-{number}-{}@riffle.test", std::process::id()),
            user: UserId::new(),
            session: String::new(),
            address: format!(
                "10.{}.{}.{}",
                (number >> 16) & 255,
                (number >> 8) & 255,
                number & 255
            ),
        }
    }

    /// Someone who has not signed in, at an address of their own.
    pub fn stranger() -> Self {
        Self::new()
    }

    /// A call from this person's browser on the website's own page, without their session.
    pub fn anonymous(&self, call: Call) -> Call {
        call.header("cf-connecting-ip", &self.address)
            .header("sec-fetch-site", "same-origin")
    }

    /// A call from this person's browser, signed in.
    pub fn signed(&self, call: Call) -> Call {
        let cookie = format!(
            "{}={}",
            riffle_service_accounts::SESSION_COOKIE,
            self.session
        );
        self.anonymous(call).header("cookie", &cookie)
    }

    /// A call from a program that holds one of this person's tokens.
    pub fn bearing(&self, token: &str, call: Call) -> Call {
        call.header("cf-connecting-ip", &self.address)
            .header("authorization", &format!("Bearer {token}"))
    }
}

/// A request to send.
pub struct Call {
    method: Method,
    path: String,
    /// The body's media type and bytes.
    body: Option<(&'static str, Vec<u8>)>,
    headers: Vec<(String, String)>,
}

impl Call {
    fn new(method: Method, path: &str, body: Option<Value>) -> Self {
        let body = body.map(|body| ("application/json", serde_json::to_vec(&body).unwrap()));
        let headers = vec![
            (
                "user-agent".to_owned(),
                "riffle-service-tests (tests@riffle.test)".to_owned(),
            ),
            ("accept".to_owned(), "application/json".to_owned()),
        ];
        Self {
            method,
            path: path.to_owned(),
            body,
            headers,
        }
    }

    /// Set a header, replacing one of the same name.
    pub fn header(mut self, name: &str, value: &str) -> Self {
        self.headers.retain(|(kept, _)| kept != name);
        self.headers.push((name.to_owned(), value.to_owned()));
        self
    }

    /// Leave a header out.
    pub fn without(mut self, name: &str) -> Self {
        self.headers.retain(|(kept, _)| kept != name);
        self
    }
}

/// A call of any method, with a JSON body when it is not a read.
pub fn call(method: Method, path: &str) -> Call {
    let body = (method != Method::GET).then(|| json!({}));
    Call::new(method, path, body)
}

pub fn get(path: &str) -> Call {
    Call::new(Method::GET, path, None)
}

pub fn delete(path: &str) -> Call {
    Call::new(Method::DELETE, path, None)
}

pub fn post(path: &str, body: Value) -> Call {
    Call::new(Method::POST, path, Some(body))
}

pub fn put(path: &str, body: Value) -> Call {
    Call::new(Method::PUT, path, Some(body))
}

/// A post whose body is bytes, not JSON.
pub fn post_bytes(path: &str, bytes: &[u8]) -> Call {
    let mut call = Call::new(Method::POST, path, None);
    call.body = Some(("application/octet-stream", bytes.to_vec()));
    call
}

/// What came back.
#[derive(Debug)]
pub struct Reply {
    pub status: StatusCode,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Reply {
    /// The stable code of the refusal, when the reply is one.
    pub fn code(&self) -> &str {
        self.body["code"].as_str().unwrap_or_default()
    }

    /// The value of a cookie the reply sets.
    pub fn cookie(&self, name: &str) -> Option<String> {
        let set = self
            .headers
            .get_all(header::SET_COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok());
        let pairs = set.filter_map(|value| value.split(';').next()?.split_once('='));
        pairs
            .filter(|(key, _)| *key == name)
            .map(|(_, value)| value.to_owned())
            .next()
    }

    /// Fail unless the reply has this status, showing its body.
    #[track_caller]
    pub fn expect(self, status: StatusCode) -> Self {
        assert_eq!(self.status, status, "{}", self.body);
        self
    }

    /// Fail unless the reply is this refusal.
    #[track_caller]
    pub fn refused(self, status: StatusCode, code: &str) -> Self {
        assert_eq!((self.status, self.code()), (status, code), "{}", self.body);
        self
    }
}

/// One server-sent event: its name, its id, and its data.
#[derive(Debug)]
pub struct Heard {
    pub name: String,
    pub id: String,
    pub data: String,
}

/// Read a stream's server-sent events until at least as many as asked have come, each within
/// five seconds. A comment, such as a keep-alive, is not an event.
pub async fn hear(body: &mut Body, count: usize) -> Vec<Heard> {
    let (mut text, mut heard) = (String::new(), Vec::new());
    while heard.len() < count {
        let frame = tokio::time::timeout(Duration::from_secs(5), body.frame())
            .await
            .expect("an event is heard within five seconds")
            .expect("the stream stays open")
            .expect("the stream does not fail");
        if let Ok(data) = frame.into_data() {
            text.push_str(std::str::from_utf8(&data).expect("a stream is text"));
        }
        while let Some((block, rest)) = text.split_once("\n\n") {
            let field = |name: &str| {
                block
                    .lines()
                    .find_map(|line| line.strip_prefix(&format!("{name}: ")))
                    .unwrap_or_default()
                    .to_owned()
            };
            if block.lines().any(|line| !line.starts_with(':')) {
                heard.push(Heard {
                    name: field("event"),
                    id: field("id"),
                    data: field("data"),
                });
            }
            text = rest.to_owned();
        }
    }
    heard
}
