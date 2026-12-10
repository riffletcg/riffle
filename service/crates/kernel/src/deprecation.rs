//! Retiring part of the API.
//!
//! Within `/v1` only additive changes are made. A removal, an adapter's retirement, or `/v2`
//! is announced on the API's changelog page and, on every response it affects, in the
//! `Deprecation` header (RFC 9745) with a `Sunset` header (RFC 8594) no earlier than the
//! notice allows. From the sunset on, it answers `410 Gone` with a problem document that says
//! where to go instead (ADR 0037).

use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use time::format_description::well_known::Rfc3339;
use time::macros::format_description;
use time::{Date, Duration, OffsetDateTime, UtcOffset};

use crate::Problem;

/// The least notice, in months, between announcing a retirement and the retirement: ADR
/// 0037 proposes twelve, and the number is the owner's to set.
pub const NOTICE_MONTHS: u8 = 12;

/// Something announced as retiring: when it was announced, when it stops being served, and
/// where to go instead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Retiring {
    pub announced: OffsetDateTime,
    pub sunset: OffsetDateTime,
    /// What replaces it: a path of the API, or the address of the page that says why it went.
    pub instead: &'static str,
}

impl Retiring {
    /// A retirement announced at a time, served until the notice has passed. A day the
    /// later month lacks, such as the 31st, runs on into the month after.
    pub fn announced(at: OffsetDateTime, instead: &'static str) -> Self {
        let at = at.to_offset(UtcOffset::UTC);
        let months = u32::from(at.month() as u8) - 1 + u32::from(NOTICE_MONTHS);
        let year = at.year() + i32::try_from(months / 12).expect("a notice is a few years at most");
        let first = Date::from_calendar_date(year, at.month().nth_next(NOTICE_MONTHS), 1)
            .expect("every month has a first day");
        let day = first + Duration::days(i64::from(at.day()) - 1);
        Self {
            announced: at,
            sunset: day.with_time(at.time()).assume_utc(),
            instead,
        }
    }

    /// The answer from the sunset on: `410 Gone`, with when it retired and where to go.
    pub fn gone(&self) -> Problem {
        let sunset = self
            .sunset
            .format(&Rfc3339)
            .expect("a date in UTC can be written");
        Problem::new(
            StatusCode::GONE,
            "request.retired",
            "This part of the API has retired.",
        )
        .with("sunset", sunset)
        .with("instead", self.instead)
    }

    /// The two headers, as RFC 9745 and RFC 8594 write them.
    pub fn headers(&self) -> [(&'static str, HeaderValue); 2] {
        let since = format!("@{}", self.announced.unix_timestamp());
        let until = self
            .sunset
            .format(format_description!(
                "[weekday repr:short], [day] [month repr:short] [year] [hour]:[minute]:[second] GMT"
            ))
            .expect("a date in UTC can be written");
        [
            (
                "deprecation",
                HeaderValue::from_str(&since).expect("digits are a header value"),
            ),
            (
                "sunset",
                HeaderValue::from_str(&until).expect("a date is a header value"),
            ),
        ]
    }
}

/// Mark every response of the routes this is layered on as retiring, and once the sunset has
/// passed, answer every request with [`Retiring::gone`] instead.
pub async fn announce(State(retiring): State<Retiring>, request: Request, next: Next) -> Response {
    let mut response = if OffsetDateTime::now_utc() < retiring.sunset {
        next.run(request).await
    } else {
        retiring.gone().into_response()
    };
    for (name, value) in retiring.headers() {
        response.headers_mut().insert(name, value);
    }
    response
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::middleware::from_fn_with_state;
    use axum::routing::get;
    use http_body_util::BodyExt;
    use time::macros::datetime;
    use tower::ServiceExt;

    use super::*;

    #[test]
    fn a_retirement_is_served_for_twelve_months_after_it_is_announced() {
        let retiring = Retiring::announced(datetime!(2027-03-15 09:30 UTC), "/v1/catalog");
        assert_eq!(retiring.sunset, datetime!(2028-03-15 09:30 UTC));
        let [(deprecation, since), (sunset, until)] = retiring.headers();
        assert_eq!(
            (deprecation, since.to_str().unwrap()),
            ("deprecation", "@1805103000")
        );
        assert_eq!(
            (sunset, until.to_str().unwrap()),
            ("sunset", "Wed, 15 Mar 2028 09:30:00 GMT")
        );
    }

    #[test]
    fn a_day_the_later_year_lacks_moves_to_the_next_month() {
        let retiring = Retiring::announced(datetime!(2028-02-29 00:00 UTC), "/v1/catalog");
        assert_eq!(retiring.sunset, datetime!(2029-03-01 00:00 UTC));
    }

    /// What a route announced as retiring at a time answers.
    async fn answer(announced: OffsetDateTime) -> Response {
        let retiring = Retiring::announced(announced, "/v1/catalog/games");
        let routes = Router::new()
            .route("/old", get(|| async { "served" }))
            .layer(from_fn_with_state(retiring, announce));
        let request = axum::http::Request::get("/old")
            .body(Body::empty())
            .unwrap();
        routes.oneshot(request).await.unwrap()
    }

    #[tokio::test]
    async fn a_route_is_served_until_its_sunset_and_gone_after_it() {
        let served = answer(OffsetDateTime::now_utc()).await;
        assert_eq!(served.status(), StatusCode::OK);
        assert!(served.headers().contains_key("sunset"));

        let gone = answer(datetime!(2024-01-10 12:00 UTC)).await;
        assert_eq!(gone.status(), StatusCode::GONE);
        assert_eq!(gone.headers()["content-type"], "application/problem+json");
        assert_eq!(gone.headers()["sunset"], "Fri, 10 Jan 2025 12:00:00 GMT");
        let body = gone.into_body().collect().await.unwrap().to_bytes();
        let problem: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(problem["code"], "request.retired");
        assert_eq!(
            (&problem["params"]["sunset"], &problem["params"]["instead"]),
            (
                &serde_json::json!("2025-01-10T12:00:00Z"),
                &serde_json::json!("/v1/catalog/games")
            )
        );
    }
}
