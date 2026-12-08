//! What a request carries besides its body: who sent it, from where, and with what client.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::Arc;
use std::time::Instant;

use axum::extract::rejection::{JsonRejection, PathRejection, QueryRejection};
use axum::extract::{
    ConnectInfo, FromRequest, FromRequestParts, MatchedPath, OptionalFromRequestParts, Request,
    State,
};
use axum::http::request::Parts;
use axum::http::{Extensions, HeaderMap, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::edge::{FromOtherSite, RequestId};
use crate::{Actor, Problem, UserId};

impl<S: Send + Sync> FromRequestParts<S> for Actor {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Problem> {
        parts
            .extensions
            .get::<Actor>()
            .cloned()
            .ok_or_else(Problem::unauthenticated)
    }
}

impl<S: Send + Sync> OptionalFromRequestParts<S> for Actor {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Option<Self>, Problem> {
        Ok(parts.extensions.get::<Actor>().cloned())
    }
}

/// A request's body as JSON. A body that is not what the route takes is refused with a
/// problem document, as everything else is.
#[derive(Debug, FromRequest)]
#[from_request(via(axum::Json), rejection(Problem))]
pub struct Body<T>(pub T);

/// The parts of a route's path that vary.
#[derive(Debug, FromRequestParts)]
#[from_request(via(axum::extract::Path), rejection(Problem))]
pub struct InPath<T>(pub T);

/// A request's query.
#[derive(Debug, FromRequestParts)]
#[from_request(via(axum::extract::Query), rejection(Problem))]
pub struct InQuery<T>(pub T);

impl From<JsonRejection> for Problem {
    fn from(rejection: JsonRejection) -> Self {
        if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
            Problem::new(
                StatusCode::PAYLOAD_TOO_LARGE,
                "request.body_too_large",
                "The body is larger than this route takes.",
            )
        } else {
            Problem::new(
                rejection.status(),
                "request.body_malformed",
                "The body is not the JSON this route takes.",
            )
        }
    }
}

impl From<PathRejection> for Problem {
    fn from(_: PathRejection) -> Self {
        // A path that names something in a form nothing has names nothing.
        Problem::not_found()
    }
}

impl From<QueryRejection> for Problem {
    fn from(rejection: QueryRejection) -> Self {
        Problem::new(
            rejection.status(),
            "request.query_malformed",
            "The query is not one this route takes.",
        )
    }
}

/// The client a request came from.
#[derive(Clone, Debug)]
pub struct Client {
    pub address: Option<IpAddr>,
    pub user_agent: String,
}

impl Client {
    /// The client of a request that reached the service from `peer`.
    ///
    /// Every request is meant to reach the service through Cloudflare's tunnel, which names
    /// the visitor's address in `CF-Connecting-IP`. Anyone can send that header, so it is
    /// believed only from a peer among the trusted `proxies`; from any other peer, or with
    /// none trusted, the address is the peer's own.
    pub fn resolve(headers: &HeaderMap, peer: Option<SocketAddr>, proxies: &Proxies) -> Self {
        let peer = peer.map(|peer| peer.ip().to_canonical());
        let forwarded = peer
            .filter(|peer| proxies.trust(*peer))
            .and_then(|_| text(headers, "cf-connecting-ip"))
            .and_then(|value| value.trim().parse().ok());
        Self {
            address: forwarded.or(peer),
            user_agent: text(headers, header::USER_AGENT.as_str())
                .unwrap_or_default()
                .to_owned(),
        }
    }

    /// The client as the edge resolved it, or, where no edge ran, as its peer alone shows it.
    pub fn of_request(headers: &HeaderMap, extensions: &Extensions) -> Self {
        extensions.get::<Self>().cloned().unwrap_or_else(|| {
            let peer = extensions
                .get::<ConnectInfo<SocketAddr>>()
                .map(|info| info.0);
            Self::resolve(headers, peer, &Proxies::default())
        })
    }

    /// The address with its last part removed, which is as much as is ever logged or kept:
    /// the first 24 bits of an IPv4 address, or the first 48 of an IPv6 one.
    pub fn prefix(&self) -> Option<String> {
        self.address.map(|address| match address {
            IpAddr::V4(v4) => format!("{}/24", Ipv4Addr::from(u32::from(v4) & 0xffff_ff00)),
            IpAddr::V6(v6) => format!(
                "{}/48",
                Ipv6Addr::from(u128::from(v6) & !((1u128 << 80) - 1))
            ),
        })
    }

    /// What requests from this client are counted under when nobody is signed in: an IPv4
    /// address, or the 64-bit network an IPv6 address is in, since one subscriber holds all
    /// of it.
    pub fn rate_key(&self) -> String {
        match self.address {
            Some(IpAddr::V4(v4)) => v4.to_string(),
            Some(IpAddr::V6(v6)) => {
                format!(
                    "{}/64",
                    Ipv6Addr::from(u128::from(v6) & !((1u128 << 64) - 1))
                )
            }
            None => "unknown".to_owned(),
        }
    }
}

impl<S: Send + Sync> FromRequestParts<S> for Client {
    type Rejection = Problem;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Problem> {
        Ok(Self::of_request(&parts.headers, &parts.extensions))
    }
}

/// The networks whose peers are trusted to name the visitor's address: the end of the tunnel
/// on this host, and nothing else.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proxies(Vec<(IpAddr, u8)>);

impl Proxies {
    /// Whether a peer is in one of the networks.
    pub fn trust(&self, peer: IpAddr) -> bool {
        self.0.iter().any(|(network, bits)| match (network, peer) {
            (IpAddr::V4(network), IpAddr::V4(peer)) => {
                let mask = u32::MAX.checked_shl(32 - u32::from(*bits)).unwrap_or(0);
                u32::from(*network) & mask == u32::from(peer) & mask
            }
            (IpAddr::V6(network), IpAddr::V6(peer)) => {
                let mask = u128::MAX.checked_shl(128 - u32::from(*bits)).unwrap_or(0);
                u128::from(*network) & mask == u128::from(peer) & mask
            }
            _ => false,
        })
    }
}

impl std::str::FromStr for Proxies {
    type Err = String;

    /// Read networks written as `127.0.0.1/32, ::1`, separated by commas. An address without
    /// a length is that address alone.
    fn from_str(text: &str) -> Result<Self, String> {
        let network = |written: &str| {
            let (address, bits) = written.split_once('/').unwrap_or((written, ""));
            let address: IpAddr = address
                .parse()
                .map_err(|_| format!("{written} is not an address"))?;
            let most = if address.is_ipv4() { 32 } else { 128 };
            let bits = match bits {
                "" => most,
                bits => bits
                    .parse()
                    .ok()
                    .filter(|bits| *bits <= most)
                    .ok_or_else(|| format!("{written} has no usable length"))?,
            };
            Ok((address.to_canonical(), bits))
        };
        text.split(',')
            .map(str::trim)
            .filter(|written| !written.is_empty())
            .map(network)
            .collect::<Result<_, String>>()
            .map(Self)
    }
}

/// A header's value, when it is present and is text.
pub fn text<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers.get(name).and_then(|value| value.to_str().ok())
}

/// The value of one cookie a request carries.
pub fn cookie<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find_map(|(key, value)| (key == name).then_some(value))
}

/// A text a person wrote, trimmed: refused with `request.field_malformed`, naming the field,
/// when it is empty, longer than `most` characters, or holds a control character other than
/// a line break.
pub fn bounded<'a>(name: &str, text: &'a str, most: usize) -> Result<&'a str, Problem> {
    let text = text.trim();
    let usable = !text.is_empty()
        && text.chars().count() <= most
        && !text
            .chars()
            .any(|letter| letter.is_control() && letter != '\n');
    if usable {
        Ok(text)
    } else {
        Err(Problem::field_malformed(name).with("length_most", most))
    }
}

/// Refuse a request that does not say which client sent it and what it accepts.
pub async fn require_client_headers(request: Request, next: Next) -> Response {
    for name in [header::USER_AGENT, header::ACCEPT] {
        if text(request.headers(), name.as_str()).is_none_or(|value| value.trim().is_empty()) {
            return Problem::new(
                StatusCode::BAD_REQUEST,
                "request.headers_required",
                "Send a User-Agent that names your client and a contact, and an Accept header.",
            )
            .with("header", name.as_str())
            .into_response();
        }
    }
    next.run(request).await
}

/// Refuse a request that changes something and was sent by another site's page.
///
/// A browser says where a request came from in `Sec-Fetch-Site`, or in `Origin` if it is
/// older. A request with neither did not come from a page, and is let through only when it
/// carries no cookie, so a session can never be used from somewhere the user is not. A
/// request [`protect`](crate::edge::protect) let in from another site carries no cookie
/// either.
pub async fn same_origin(State(origin): State<Arc<str>>, request: Request, next: Next) -> Response {
    let safe = matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    );
    let let_in = request.extensions().get::<FromOtherSite>().is_some();
    if safe || let_in || came_from(request.headers(), &origin) {
        next.run(request).await
    } else {
        Problem::new(
            StatusCode::FORBIDDEN,
            "request.cross_origin",
            "This request came from another site.",
        )
        .into_response()
    }
}

fn came_from(headers: &HeaderMap, origin: &str) -> bool {
    if let Some(site) = text(headers, "sec-fetch-site") {
        return matches!(site, "same-origin" | "none");
    }
    match text(headers, header::ORIGIN.as_str()) {
        Some(sent) => sent == origin,
        None => !headers.contains_key(header::COOKIE),
    }
}

/// Write one line per request: the method, the route, the status, the time taken, the
/// request's id, the user's id, and the truncated address. Never a body, a query, or a name.
pub async fn log(request: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = request.method().clone();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map_or_else(|| "unmatched".to_owned(), |path| path.as_str().to_owned());
    let request_id = request
        .extensions()
        .get::<RequestId>()
        .map(ToString::to_string);
    let address = Client::of_request(request.headers(), request.extensions()).prefix();

    let response = next.run(request).await;

    tracing::info!(
        target: "riffle::request",
        %method,
        route,
        status = response.status().as_u16(),
        duration_ms = started.elapsed().as_secs_f64() * 1000.0,
        request_id,
        user_id = response.extensions().get::<UserId>().map(ToString::to_string),
        address,
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&str, &str)]) -> HeaderMap {
        pairs
            .iter()
            .map(|(name, value)| (name.parse().unwrap(), value.parse().unwrap()))
            .collect::<HeaderMap<_>>()
    }

    #[test]
    fn an_address_is_kept_only_as_its_network() {
        let tunnel: Proxies = "127.0.0.1/32".parse().unwrap();
        let peer = Some(SocketAddr::from(([127, 0, 0, 1], 40000)));
        let v4 = Client::resolve(
            &headers(&[("cf-connecting-ip", "203.0.113.77")]),
            peer,
            &tunnel,
        );
        assert_eq!(v4.prefix().as_deref(), Some("203.0.113.0/24"));
        assert_eq!(v4.rate_key(), "203.0.113.77");

        let v6 = Client::resolve(
            &headers(&[("cf-connecting-ip", "2001:db8:1:2:3:4:5:6")]),
            peer,
            &tunnel,
        );
        assert_eq!(v6.prefix().as_deref(), Some("2001:db8:1::/48"));
        assert_eq!(v6.rate_key(), "2001:db8:1:2::/64");
    }

    #[test]
    fn the_visitors_address_is_believed_only_from_a_trusted_proxy() {
        let forwarded = headers(&[("cf-connecting-ip", "203.0.113.77")]);
        let stranger = Some(SocketAddr::from(([198, 51, 100, 9], 40000)));
        let tunnel: Proxies = "10.0.0.0/8, ::1".parse().unwrap();
        let address = |peer, proxies: &Proxies| Client::resolve(&forwarded, peer, proxies).address;

        assert_eq!(address(stranger, &tunnel), stranger.map(|peer| peer.ip()));
        assert_eq!(
            address(stranger, &Proxies::default()),
            stranger.map(|peer| peer.ip())
        );
        let inside = Some(SocketAddr::from(([10, 1, 2, 3], 40000)));
        assert_eq!(
            address(inside, &tunnel),
            Some("203.0.113.77".parse().unwrap())
        );
        let mapped = Some("[::ffff:10.1.2.3]:40000".parse().unwrap());
        assert_eq!(
            address(mapped, &tunnel),
            Some("203.0.113.77".parse().unwrap())
        );
        let local = Some("[::1]:40000".parse().unwrap());
        assert_eq!(
            address(local, &tunnel),
            Some("203.0.113.77".parse().unwrap())
        );
        assert_eq!(address(None, &tunnel), None);

        assert!("10.0.0.0/33".parse::<Proxies>().is_err());
        assert!("tunnel".parse::<Proxies>().is_err());
        assert_eq!("".parse::<Proxies>(), Ok(Proxies::default()));
    }

    #[test]
    fn a_written_field_is_trimmed_and_held_to_its_length() {
        assert_eq!(bounded("name", "  Burn  ", 4), Ok("Burn"));
        assert_eq!(bounded("note", "two\nlines", 9), Ok("two\nlines"));
        for refused in ["", "   ", "Burns", "a\u{7}"] {
            let problem = bounded("name", refused, 4).unwrap_err();
            assert_eq!(problem.code, "request.field_malformed");
            assert_eq!(problem.params["field"], "name");
            assert_eq!(problem.params["length_most"], 4);
        }
    }

    #[test]
    fn a_request_from_another_site_is_told_apart_from_the_sites_own() {
        let origin = "https://riffle.gg";
        assert!(came_from(
            &headers(&[("sec-fetch-site", "same-origin")]),
            origin
        ));
        assert!(!came_from(
            &headers(&[("sec-fetch-site", "cross-site")]),
            origin
        ));
        assert!(came_from(&headers(&[("origin", origin)]), origin));
        assert!(!came_from(
            &headers(&[("origin", "https://example.com")]),
            origin
        ));
        assert!(came_from(&headers(&[]), origin));
        assert!(!came_from(&headers(&[("cookie", "a=b")]), origin));
    }

    #[test]
    fn one_cookie_is_read_from_several() {
        let headers = headers(&[("cookie", "a=1; __Host-riffle_session=rfs_x; b=2")]);
        assert_eq!(cookie(&headers, "__Host-riffle_session"), Some("rfs_x"));
        assert_eq!(cookie(&headers, "missing"), None);
    }
}
