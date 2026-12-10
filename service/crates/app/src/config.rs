//! The service's configuration, read from the environment once at start.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use object_store::ObjectStore;
use object_store::memory::InMemory;
use object_store::prefix::PrefixStore;
use riffle_service_flags::Flags;
use riffle_service_kernel::db::{Credentials, Settings as DatabaseSettings};
use riffle_service_kernel::request::Proxies;
use riffle_service_limits::Limit;
use riffle_service_mail::{Logged, Mailer, Off, Smtp};
use riffle_service_releases::Bucket;
use riffle_service_releases::signing::Cosign;
use sqlx::postgres::PgSslMode;
use url::Url;

/// Every variable the service reads starts with this, but for the standard `PGSSLMODE` and
/// `PGSSLROOTCERT`, which the database's driver reads.
const PREFIX: &str = "RIFFLE_SERVICE_";

/// Where clients reach the API unless `RIFFLE_SERVICE_PUBLIC_URL` says otherwise.
pub const PUBLIC_URL: &str = "https://api.riffle.gg";

/// Where people who use Riffle write, unless `RIFFLE_SERVICE_SUPPORT_EMAIL` says otherwise.
pub const SUPPORT_EMAIL: &str = "support@riffle.gg";

/// What the service needs to know before it starts.
#[derive(Clone, Debug)]
pub struct Config {
    /// The address the service listens on.
    pub listen: SocketAddr,
    /// The website's origin, which sign-in links lead to and passkeys are bound to.
    pub origin: Url,
    /// Where clients reach the API, as its description names it.
    pub public_url: Url,
    /// The networks whose peers are trusted to name the visitor's address, which is the
    /// tunnel's end on this host. With none, every address is the peer's own.
    pub trusted_proxies: Proxies,
    pub database: DatabaseSettings,
    /// How mail is sent, if it is.
    pub mail: Mail,
    /// Where people who use Riffle write, which push services are also given to reach the
    /// service's operator about its pushes (RFC 8292).
    pub support_email: String,
    /// Where the log of erasures is kept, which must outlive the database.
    pub erasure_log: StoreAddress,
    /// Where the public data releases are read from, when this copy loads them.
    pub releases: Option<StoreAddress>,
    /// Where the private channel's releases are read from, with a credential of the
    /// service's own, when this copy loads them.
    pub private_releases: Option<StoreAddress>,
    pub flags: Flags,
    /// The moderation area's rules. The words that hold a text are read from a file, one to
    /// a line, and where rights holders write is `LEGAL_EMAIL`; every number keeps its
    /// default.
    pub moderation: riffle_service_moderation::Settings,
    /// How many requests a minute one account or token may make of one area.
    pub read: Limit,
    pub write: Limit,
    /// How many requests a minute one address may make of one area when nobody is signed in.
    pub anonymous: Limit,
    /// How many requests a minute one caller may make of a route that lists other people's
    /// public content.
    pub listing: Limit,
    /// The oldest version of the apps whose changes sync accepts. With none, any is.
    pub minimum_client: Option<String>,
    /// The most bytes one space may hold of synced data. The default of 1 GiB is a guess,
    /// to be set from what spaces turn out to hold.
    pub space_quota: u64,
    /// The consented feed, when this copy keeps one.
    pub consented: Option<Consented>,
}

/// How the service sends mail. With no provider it sends none, and what would send it is
/// refused, so sign-in is by passkey alone.
#[derive(Clone, Debug, PartialEq)]
pub enum Mail {
    /// No provider: nothing is sent.
    Off,
    /// Each message is written to the log instead, on a developer's own machine.
    Log,
    /// Any provider that speaks SMTP, at an address such as `smtps://user:password@host`.
    Smtp { url: String, from: String },
    /// Amazon SES, through its SMTP interface in a region, with the SMTP credentials it issued.
    AmazonSes {
        region: String,
        username: String,
        password: String,
        from: String,
    },
}

/// What the consented feed is kept with: the secret contributors' pseudonyms are made with,
/// read from a file so it is never in the environment, and the digest of the platform's
/// token, so the service never holds the token itself.
#[derive(Clone, Debug)]
pub struct Consented {
    pub secret: Vec<u8>,
    pub reader_digest: String,
}

/// An object store's address and what it takes to reach it.
#[derive(Clone, Debug, PartialEq)]
pub struct StoreAddress {
    /// Such as `s3://bucket/folder`, `file:///var/lib/riffle/erasures`, or `memory:///`.
    pub url: Url,
    /// The store's own settings, such as `endpoint` and `access_key_id`.
    pub options: Vec<(String, String)>,
}

/// The settings an object store may be given, each read from `<address variable>_<NAME>`.
/// A secret is read from the file its variable names, so it is never in the environment.
const STORE_OPTIONS: &[&str] = &[
    "ENDPOINT",
    "REGION",
    "ACCESS_KEY_ID",
    "SECRET_ACCESS_KEY_FILE",
];

impl StoreAddress {
    /// Open the store. An address that only this process can see holds nothing after it stops.
    pub fn open(&self) -> Result<Arc<dyn ObjectStore>, String> {
        if self.url.scheme() == "memory" {
            return Ok(Arc::new(InMemory::new()));
        }
        let (store, path) = object_store::parse_url_opts(&self.url, self.options.iter().cloned())
            .map_err(|error| format!("{}: {error}", self.url))?;
        Ok(Arc::new(PrefixStore::new(store, path)))
    }

    /// Open the store as a bucket of releases, whose signatures `cosign` checks.
    pub fn bucket(&self) -> Result<Bucket, String> {
        Ok(Bucket {
            address: self.url.to_string(),
            store: self.open()?,
            verifier: Arc::new(Cosign::default()),
        })
    }
}

impl Config {
    /// Read the configuration from the process's environment.
    pub fn from_env() -> Result<Self, String> {
        Self::read(|name| std::env::var(name).ok())
    }

    /// Read the configuration from wherever `var` looks a variable up.
    pub fn read(var: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let optional =
            |name: &str| var(&format!("{PREFIX}{name}")).filter(|value| !value.trim().is_empty());
        let required =
            |name: &str| optional(name).ok_or_else(|| format!("{PREFIX}{name} is not set"));
        fn parsed<T: std::str::FromStr>(name: &str, value: String) -> Result<T, String>
        where
            T::Err: std::fmt::Display,
        {
            value
                .parse()
                .map_err(|error| format!("{PREFIX}{name} is not usable: {error}"))
        }
        let or = |name: &str, default: &str| optional(name).unwrap_or_else(|| default.to_owned());
        // A file a variable names, which is how a secret is given.
        let file = |name: &str, path: &str| {
            std::fs::read_to_string(path)
                .map_err(|error| format!("{PREFIX}{name} names {path}: {error}"))
        };
        let store = |name: &str| -> Result<Option<StoreAddress>, String> {
            let Some(url) = optional(name) else {
                return Ok(None);
            };
            let mut options = Vec::new();
            for option in STORE_OPTIONS {
                if let Some(value) = optional(&format!("{name}_{option}")) {
                    let (key, value) = match option.strip_suffix("_FILE") {
                        Some(key) => {
                            let read = file(&format!("{name}_{option}"), &value)?;
                            (key, read.trim().to_owned())
                        }
                        None => (*option, value),
                    };
                    options.push((key.to_lowercase(), value));
                }
            }
            Ok(Some(StoreAddress {
                url: parsed(name, url)?,
                options,
            }))
        };

        let held_words = match optional("HELD_WORDS_FILE") {
            Some(path) => file("HELD_WORDS_FILE", &path)?
                .lines()
                .map(|word| word.trim().to_lowercase())
                .filter(|word| !word.is_empty())
                .collect(),
            None => Vec::new(),
        };

        let mail = match (optional("SMTP_URL"), optional("SES_REGION")) {
            (None, None) => Mail::Off,
            (Some(url), None) if url == "log" => Mail::Log,
            (Some(url), None) => Mail::Smtp {
                url,
                from: required("MAIL_FROM")?,
            },
            (None, Some(region)) => Mail::AmazonSes {
                region,
                username: required("SES_USERNAME")?,
                password: file("SES_PASSWORD_FILE", &required("SES_PASSWORD_FILE")?)?
                    .trim()
                    .to_owned(),
                from: required("MAIL_FROM")?,
            },
            (Some(_), Some(_)) => {
                return Err(format!(
                    "{PREFIX}SMTP_URL and {PREFIX}SES_REGION name two mail providers; set one"
                ));
            }
        };

        let consented = match (
            optional("CONSENTED_SECRET_FILE"),
            optional("CONSENTED_READER_DIGEST"),
        ) {
            (None, None) => None,
            (Some(path), Some(reader_digest)) => Some(Consented {
                secret: file("CONSENTED_SECRET_FILE", &path)?
                    .trim()
                    .as_bytes()
                    .to_vec(),
                reader_digest,
            }),
            _ => {
                return Err(format!(
                    "{PREFIX}CONSENTED_SECRET_FILE and {PREFIX}CONSENTED_READER_DIGEST are set together or not at all"
                ));
            }
        };

        // The standard variable that sets how the database is reached, checked here so that a
        // misspelt mode stops the start instead of being read as the default.
        if let Some(mode) = var("PGSSLMODE") {
            mode.parse::<PgSslMode>()
                .map_err(|error| format!("PGSSLMODE is not usable: {error}"))?;
        }

        Ok(Self {
            listen: parsed("LISTEN", or("LISTEN", "0.0.0.0:8080"))?,
            origin: parsed("ORIGIN", required("ORIGIN")?)?,
            public_url: parsed("PUBLIC_URL", or("PUBLIC_URL", PUBLIC_URL))?,
            trusted_proxies: parsed("TRUSTED_PROXIES", or("TRUSTED_PROXIES", ""))?,
            database: DatabaseSettings {
                host: required("DATABASE_HOST")?,
                port: parsed("DATABASE_PORT", or("DATABASE_PORT", "5432"))?,
                name: required("DATABASE_NAME")?,
                credentials: Credentials::Directory(PathBuf::from(required(
                    "DATABASE_CREDENTIALS",
                )?)),
                connections: parsed("DATABASE_CONNECTIONS", or("DATABASE_CONNECTIONS", "4"))?,
            },
            mail,
            support_email: or("SUPPORT_EMAIL", SUPPORT_EMAIL),
            erasure_log: store("ERASURE_LOG")?
                .ok_or_else(|| format!("{PREFIX}ERASURE_LOG is not set"))?,
            releases: store("RELEASES")?,
            private_releases: store("PRIVATE_RELEASES")?,
            moderation: riffle_service_moderation::Settings {
                held_words,
                legal_email: or("LEGAL_EMAIL", riffle_service_moderation::LEGAL_EMAIL),
                ..Default::default()
            },
            flags: Flags::on(
                or("FLAGS", "")
                    .split(',')
                    .map(str::trim)
                    .filter(|name| !name.is_empty()),
            ),
            read: Limit::per_minute(
                "read",
                parsed("READS_PER_MINUTE", or("READS_PER_MINUTE", "600"))?,
            ),
            write: Limit::per_minute(
                "write",
                parsed("WRITES_PER_MINUTE", or("WRITES_PER_MINUTE", "120"))?,
            ),
            anonymous: Limit::per_minute(
                "anonymous",
                parsed("ANONYMOUS_PER_MINUTE", or("ANONYMOUS_PER_MINUTE", "1200"))?,
            ),
            listing: Limit::per_minute(
                "listing",
                parsed("LISTINGS_PER_MINUTE", or("LISTINGS_PER_MINUTE", "60"))?,
            ),
            minimum_client: optional("MINIMUM_CLIENT"),
            space_quota: match optional("SPACE_QUOTA_BYTES") {
                Some(bytes) => parsed("SPACE_QUOTA_BYTES", bytes)?,
                None => riffle_service_changes::SPACE_QUOTA,
            },
            consented,
        })
    }

    /// What sends the service's mail.
    pub fn mailer(&self) -> Result<Arc<dyn Mailer>, String> {
        Ok(match &self.mail {
            Mail::Off => Arc::new(Off),
            Mail::Log => Arc::new(Logged),
            Mail::Smtp { url, from } => Arc::new(Smtp::new(url, from)?),
            Mail::AmazonSes {
                region,
                username,
                password,
                from,
            } => Arc::new(Smtp::amazon_ses(region, username, password, from)?),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEAST: &[(&str, &str)] = &[
        ("RIFFLE_SERVICE_ORIGIN", "https://riffle.example"),
        ("RIFFLE_SERVICE_DATABASE_HOST", "localhost"),
        ("RIFFLE_SERVICE_DATABASE_NAME", "riffle"),
        ("RIFFLE_SERVICE_DATABASE_CREDENTIALS", "/run/credentials"),
        ("RIFFLE_SERVICE_ERASURE_LOG", "memory:///"),
    ];

    fn read(extra: &[(&str, &str)], without: &str) -> Result<Config, String> {
        Config::read(|name| {
            let found = extra
                .iter()
                .chain(LEAST)
                .find(|(key, _)| *key == name && *key != without);
            found.map(|(_, value)| (*value).to_owned())
        })
    }

    #[test]
    fn the_least_configuration_fills_in_the_rest() {
        let config = read(&[], "").expect("the least configuration is enough");
        assert_eq!(config.listen.port(), 8080);
        assert_eq!(config.database.port, 5432);
        assert_eq!(config.read.requests, 600);
        assert_eq!(config.anonymous.requests, 1200);
        assert_eq!(config.listing.requests, 60);
        assert_eq!(config.space_quota, 1 << 30);
        assert_eq!(config.public_url.as_str(), "https://api.riffle.gg/");
        assert_eq!(config.trusted_proxies, Proxies::default());
        assert!(config.releases.is_none());
        assert_eq!(config.mail, Mail::Off);
        assert_eq!(config.support_email, "support@riffle.gg");
        assert!(config.private_releases.is_none());
    }

    #[test]
    fn mail_goes_through_one_provider_with_its_sender() {
        let smtp = read(
            &[
                (
                    "RIFFLE_SERVICE_SMTP_URL",
                    "smtps://user:password@smtp.example",
                ),
                ("RIFFLE_SERVICE_MAIL_FROM", "Riffle <hello@riffle.example>"),
            ],
            "",
        )
        .expect("an SMTP provider is read");
        assert!(matches!(smtp.mail, Mail::Smtp { .. }));
        let error = read(
            &[(
                "RIFFLE_SERVICE_SMTP_URL",
                "smtps://user:password@smtp.example",
            )],
            "",
        )
        .unwrap_err();
        assert_eq!(error, "RIFFLE_SERVICE_MAIL_FROM is not set");
        let error = read(
            &[
                ("RIFFLE_SERVICE_SMTP_URL", "log"),
                ("RIFFLE_SERVICE_SES_REGION", "eu-west-1"),
            ],
            "",
        )
        .unwrap_err();
        assert!(error.contains("two mail providers"), "{error}");

        let password =
            std::env::temp_dir().join(format!("riffle-service-ses-{}", std::process::id()));
        std::fs::write(&password, "made-up\n").expect("the temporary folder can be written");
        let ses = read(
            &[
                ("RIFFLE_SERVICE_SES_REGION", "eu-west-1"),
                ("RIFFLE_SERVICE_SES_USERNAME", "AKIAEXAMPLE"),
                (
                    "RIFFLE_SERVICE_SES_PASSWORD_FILE",
                    password.to_str().unwrap(),
                ),
                ("RIFFLE_SERVICE_MAIL_FROM", "Riffle <no-reply@riffle.gg>"),
            ],
            "",
        );
        std::fs::remove_file(&password).ok();
        let ses = ses.expect("Amazon SES is read");
        assert_eq!(
            ses.mail,
            Mail::AmazonSes {
                region: "eu-west-1".to_owned(),
                username: "AKIAEXAMPLE".to_owned(),
                password: "made-up".to_owned(),
                from: "Riffle <no-reply@riffle.gg>".to_owned(),
            }
        );
        assert!(ses.mailer().is_ok());
    }

    #[test]
    fn the_tunnels_end_is_named_as_networks() {
        let config = read(
            &[("RIFFLE_SERVICE_TRUSTED_PROXIES", "127.0.0.1/32, ::1")],
            "",
        )
        .expect("networks are read");
        assert!(config.trusted_proxies.trust("::1".parse().unwrap()));
        assert!(!config.trusted_proxies.trust("10.0.0.1".parse().unwrap()));
        let error = read(&[("RIFFLE_SERVICE_TRUSTED_PROXIES", "the tunnel")], "").unwrap_err();
        assert!(
            error.starts_with("RIFFLE_SERVICE_TRUSTED_PROXIES is not usable"),
            "{error}"
        );
    }

    #[test]
    fn a_misspelt_database_mode_stops_the_start() {
        let error = read(&[("PGSSLMODE", "verify_full")], "").unwrap_err();
        assert!(error.starts_with("PGSSLMODE is not usable"), "{error}");
        assert!(read(&[("PGSSLMODE", "verify-full")], "").is_ok());
    }

    #[test]
    fn a_setting_that_is_missing_is_named() {
        for (name, _) in LEAST {
            assert_eq!(read(&[], name).unwrap_err(), format!("{name} is not set"));
        }
    }

    #[test]
    fn a_setting_that_cannot_be_read_is_named() {
        let error = read(&[("RIFFLE_SERVICE_LISTEN", "everywhere")], "").unwrap_err();
        assert!(
            error.starts_with("RIFFLE_SERVICE_LISTEN is not usable"),
            "{error}"
        );
    }

    #[test]
    fn a_store_takes_its_own_settings_and_reads_its_secret_from_a_file() {
        let secret =
            std::env::temp_dir().join(format!("riffle-service-config-{}", std::process::id()));
        std::fs::write(&secret, "made-up\n").expect("the temporary folder can be written");
        let path = secret.to_str().expect("the temporary path is text");
        let config = read(
            &[
                ("RIFFLE_SERVICE_RELEASES", "s3://releases/data"),
                (
                    "RIFFLE_SERVICE_RELEASES_ENDPOINT",
                    "https://objects.example",
                ),
                ("RIFFLE_SERVICE_RELEASES_ACCESS_KEY_ID", "reader"),
                ("RIFFLE_SERVICE_RELEASES_SECRET_ACCESS_KEY_FILE", path),
            ],
            "",
        );
        std::fs::remove_file(&secret).ok();
        let releases = config
            .expect("the store's settings are read")
            .releases
            .expect("the store is named");
        assert_eq!(
            releases.options,
            [
                ("endpoint".to_owned(), "https://objects.example".to_owned()),
                ("access_key_id".to_owned(), "reader".to_owned()),
                ("secret_access_key".to_owned(), "made-up".to_owned()),
            ]
        );
        assert!(releases.open().is_ok());
    }

    #[test]
    fn the_consented_feed_needs_its_secret_and_its_reader_together() {
        let error = read(&[("RIFFLE_SERVICE_CONSENTED_READER_DIGEST", "abc")], "").unwrap_err();
        assert!(error.contains("set together"), "{error}");
        assert!(read(&[], "").expect("no feed is fine").consented.is_none());
    }

    #[test]
    fn flags_are_named_in_a_list() {
        let config =
            read(&[("RIFFLE_SERVICE_FLAGS", "social.comments, ")], "").expect("the flags are read");
        assert!(config.flags.is_on(&riffle_service_social::COMMENTS));
    }
}
