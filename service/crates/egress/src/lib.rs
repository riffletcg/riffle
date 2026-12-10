//! The one way the service calls an address on the internet that it does not run: a
//! webhook a user chose, a push service, or a profile page a user claims.
//!
//! Each address must be HTTPS on the standard port with a public name and never a number.
//! When a call is made, the name is resolved and every address it stands for must be public:
//! an address on a private network, the machine itself, or a link-local range is refused,
//! and the connection is made to the addresses that were checked, so a name that changes its
//! answer between the check and the call gains nothing. Each call has a time limit, follows
//! no redirect, and reads no more of the answer than its caller asks for.

#![forbid(unsafe_code)]

use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::HeaderMap;
use riffle_service_kernel::{Problem, Result};
use url::{Host, Url};

/// How long one call out may take, from resolving the name to the end of the answer.
const CALL_TIME: Duration = Duration::from_secs(10);

/// An address the service may call: HTTPS, the standard port, no credentials, and a name
/// that is not a number and not one only a private network knows.
pub fn public_https(address: &str) -> Option<Url> {
    let url = Url::parse(address).ok()?;
    let public_name = match url.host() {
        Some(Host::Domain(name)) => {
            let name = name.to_ascii_lowercase();
            name.contains('.')
                && !["localhost", ".local", ".internal", ".lan"]
                    .iter()
                    .any(|end| name.ends_with(end))
        }
        _ => false,
    };
    let plain = url.username().is_empty() && url.password().is_none() && url.port().is_none();
    (url.scheme() == "https" && public_name && plain).then_some(url)
}

/// Whether an address is on the public internet. Private, shared, loopback, link-local,
/// documentation, benchmarking, reserved, and multicast ranges are not, and neither is an
/// IPv6 address that carries one of those IPv4 addresses inside it.
pub fn is_public(address: IpAddr) -> bool {
    match address {
        IpAddr::V4(v4) => is_public_v4(v4),
        IpAddr::V6(v6) => is_public_v6(v6),
    }
}

fn is_public_v4(address: Ipv4Addr) -> bool {
    let [a, b, c, _] = address.octets();
    !(address.is_unspecified()
        || address.is_private()
        || address.is_loopback()
        || address.is_link_local()
        || address.is_broadcast()
        || address.is_documentation()
        || address.is_multicast()
        || a == 0
        // Shared address space, for carrier-grade NAT.
        || (a == 100 && (64..128).contains(&b))
        // Protocol assignments.
        || (a == 192 && b == 0 && c == 0)
        // Benchmarking.
        || (a == 198 && (18..20).contains(&b))
        // Reserved for future use.
        || a >= 240)
}

fn is_public_v6(address: Ipv6Addr) -> bool {
    if let Some(v4) = address.to_ipv4_mapped() {
        return is_public_v4(v4);
    }
    let segments = address.segments();
    // The well-known prefix for translating IPv4 addresses.
    if segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0] {
        let [a, b] = segments[6].to_be_bytes();
        let [c, d] = segments[7].to_be_bytes();
        return is_public_v4(Ipv4Addr::new(a, b, c, d));
    }
    !(address.is_unspecified()
        || address.is_loopback()
        || address.is_multicast()
        || address.is_unique_local()
        || address.is_unicast_link_local()
        // Documentation.
        || segments[..2] == [0x2001, 0xdb8]
        // 6to4, which carries an IPv4 address the check above cannot see.
        || segments[0] == 0x2002)
}

/// How names are looked up: by the operating system in a running service, or from a fixed
/// table in a test, which reaches no network.
#[derive(Clone, Debug, Default)]
pub enum Names {
    /// Ask the operating system.
    #[default]
    System,
    /// Read each name's addresses from the table; a name not in it resolves to nothing.
    Fixed(HashMap<String, Vec<IpAddr>>),
}

/// Why a call out was refused before it was made.
#[derive(Debug)]
struct Private(String);

impl std::fmt::Display for Private {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} resolves to an address that is not public",
            self.0
        )
    }
}

impl std::error::Error for Private {}

impl Resolve for Names {
    fn resolve(&self, name: Name) -> Resolving {
        let names = self.clone();
        Box::pin(async move {
            let name = name.as_str().to_owned();
            let found: Vec<IpAddr> = match names {
                Names::System => tokio::net::lookup_host((name.as_str(), 0))
                    .await?
                    .map(|address| address.ip())
                    .collect(),
                Names::Fixed(table) => table.get(&name).cloned().unwrap_or_default(),
            };
            if found.is_empty() || !found.iter().copied().all(is_public) {
                return Err(Box::new(Private(name)) as Box<dyn std::error::Error + Send + Sync>);
            }
            let addresses: Addrs =
                Box::new(found.into_iter().map(|address| SocketAddr::new(address, 0)));
            Ok(addresses)
        })
    }
}

/// The one way the service calls an address outside itself.
#[derive(Clone)]
pub struct Egress {
    client: reqwest::Client,
}

impl Egress {
    /// A client that looks names up as given and calls itself the agent named.
    pub fn new(names: Names, agent: &str) -> std::result::Result<Self, String> {
        let client = reqwest::Client::builder()
            .dns_resolver(Arc::new(names))
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(CALL_TIME)
            .user_agent(agent)
            .build()
            .map_err(|error| format!("the client for calls out cannot be built: {error}"))?;
        Ok(Self { client })
    }

    /// Post a body to a public address, and give the status it answered with.
    pub async fn post(&self, url: &Url, headers: HeaderMap, body: Vec<u8>) -> Result<u16> {
        let request = self.client.post(public(url)?).headers(headers).body(body);
        Ok(sent(request.send().await)?.status().as_u16())
    }

    /// Read a public page, and give the status it answered with and at most `most` bytes of
    /// its text; the rest is never read.
    pub async fn read(&self, url: &Url, most: usize) -> Result<(u16, String)> {
        let mut response = sent(self.client.get(public(url)?).send().await)?;
        let mut body = Vec::new();
        while body.len() < most {
            match sent(response.chunk().await)? {
                Some(chunk) => body.extend_from_slice(&chunk),
                None => break,
            }
        }
        body.truncate(most);
        let status = response.status().as_u16();
        Ok((status, String::from_utf8_lossy(&body).into_owned()))
    }
}

/// The address, if the service may call it.
fn public(url: &Url) -> Result<Url> {
    public_https(url.as_str()).ok_or_else(refused)
}

/// What a call gave, or why it gave nothing.
fn sent<T>(answered: reqwest::Result<T>) -> Result<T> {
    answered.map_err(|error| {
        if is_private(&error) {
            refused()
        } else {
            tracing::warn!(target: "riffle::egress", %error, "a call out failed");
            unreachable()
        }
    })
}

fn refused() -> Problem {
    Problem::invalid(
        "egress.address_refused",
        "The address is not a public one the service may call.",
    )
}

fn unreachable() -> Problem {
    Problem::unavailable("egress.unreachable", "The address did not answer.")
}

fn is_private(error: &reqwest::Error) -> bool {
    let mut cause: Option<&(dyn std::error::Error + 'static)> = Some(error);
    while let Some(error) = cause {
        if error.is::<Private>() {
            return true;
        }
        cause = error.source();
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_addresses_on_the_public_internet_are_public() {
        for public in ["93.184.215.14", "1.1.1.1", "2606:4700:4700::1111"] {
            assert!(is_public(public.parse().unwrap()), "{public}");
        }
        for private in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "0.0.0.0",
            "192.0.2.1",
            "198.18.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::1",
            "::",
            "fc00::1",
            "fe80::1",
            "ff02::1",
            "2001:db8::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "64:ff9b::a00:1",
            "2002:a00:1::1",
        ] {
            assert!(!is_public(private.parse().unwrap()), "{private}");
        }
    }

    #[tokio::test]
    async fn a_call_to_a_name_that_resolves_to_a_private_address_is_refused_before_it_is_made() {
        let resolving = |address: &str| {
            Names::Fixed(HashMap::from([(
                "hooks.example.com".to_owned(),
                vec![
                    "93.184.215.14".parse().unwrap(),
                    address.parse::<IpAddr>().unwrap(),
                ],
            )]))
        };
        let url: Url = "https://hooks.example.com/riffle".parse().unwrap();
        for address in ["127.0.0.1", "10.0.0.8", "169.254.169.254", "::1"] {
            let egress = Egress::new(resolving(address), "Riffle tests").unwrap();
            let posted = egress.post(&url, HeaderMap::new(), b"{}".to_vec()).await;
            let read = egress.read(&url, 1024).await;
            for refused in [posted.unwrap_err(), read.unwrap_err()] {
                assert_eq!(refused.code, "egress.address_refused", "{address}");
            }
        }
        let unknown = Egress::new(Names::Fixed(HashMap::new()), "Riffle tests").unwrap();
        let refused = unknown.read(&url, 1024).await.unwrap_err();
        assert_eq!(refused.code, "egress.address_refused");
        for literal in [
            "https://127.0.0.1/",
            "https://[::1]/",
            "http://hooks.example.com/",
        ] {
            let refused = unknown
                .post(&literal.parse().unwrap(), HeaderMap::new(), Vec::new())
                .await
                .unwrap_err();
            assert_eq!(refused.code, "egress.address_refused", "{literal}");
        }
    }
}
