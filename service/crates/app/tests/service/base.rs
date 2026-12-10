//! What every route shares: the checks a request passes before its area sees it, the
//! headers every answer carries, the problem documents refusals are written as, the budgets,
//! retry-safe writes, the database's refusals, the flags, and the description.

use std::collections::BTreeMap;

use axum::extract::FromRequestParts;
use axum::http::{Method, StatusCode, header};
use http_body_util::BodyExt;
use riffle_service::BODY_MOST;
use riffle_service_idempotency as idempotency;
use riffle_service_kernel::contract::{self, Access};
use riffle_service_kernel::edge::RESERVED_KEY;
use riffle_service_kernel::{Actor, Problem, SpaceId, TrustLevel, Via, db};
use riffle_service_limits::{Limit, Limiter, Postgres};
use riffle_service_testing::service_root;
use serde_json::json;
use time::OffsetDateTime;
use uuid::Uuid;

use crate::harness::{Harness, ORIGIN, Person, call, delete, get, post};

#[tokio::test]
async fn the_health_route_answers_whoever_asks() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let reply = harness.send(get("/v1/health")).await.expect(StatusCode::OK);
    assert_eq!(reply.body, json!({ "status": "ok" }));
}

#[tokio::test]
async fn a_request_that_does_not_name_its_client_is_refused_by_the_header_it_lacks() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    for missing in ["user-agent", "accept"] {
        let reply = harness.send(get("/v1/health").without(missing)).await;
        let reply = reply.refused(StatusCode::BAD_REQUEST, "request.headers_required");
        assert_eq!(reply.body["params"]["header"], missing);
    }
}

#[tokio::test]
async fn a_refusal_is_a_problem_document_with_a_stable_code() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let reply = harness
        .send(get("/v1/nothing/here"))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    assert_eq!(
        reply.headers[header::CONTENT_TYPE],
        "application/problem+json"
    );
    assert_eq!(reply.body["type"], "urn:riffle:problem:request.not_found");
    assert_eq!(reply.body["status"], 404);
    assert!(
        reply.body["title"]
            .as_str()
            .is_some_and(|title| !title.is_empty())
    );
}

#[tokio::test]
async fn a_body_in_the_wrong_shape_is_refused_before_the_route_runs() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let reply = harness
        .send(person.signed(post("/v1/accounts/consents", json!(["not", "a", "grant"]))))
        .await;
    reply.refused(StatusCode::BAD_REQUEST, "request.body_malformed");
    let reply = harness
        .send(person.signed(get("/v1/accounts/security-events?page_size=many")))
        .await;
    reply.refused(StatusCode::BAD_REQUEST, "request.query_malformed");
}

/// A path of the description with each of its variable parts filled in, in a form the route
/// takes, so that a route answers for who may call it and not for a malformed path.
fn filled(path: &str) -> String {
    path.split('/')
        .map(|part| {
            match part
                .strip_prefix('{')
                .and_then(|part| part.strip_suffix('}'))
            {
                Some(name) if name.ends_with("id") => "0190d3f4-1e2a-7000-8000-000000000001",
                Some("game") => "mtg",
                Some("kind") => "list",
                Some("purpose") => "miss_report",
                Some("round") => "1",
                Some(_) => "nothing",
                None => part,
            }
        })
        .collect::<Vec<_>>()
        .join("/")
}

#[tokio::test]
async fn every_operation_says_who_may_call_it_and_a_signed_out_call_agrees() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let stranger = Person::stranger();
    let mut description = riffle_service::description();
    let mut disagreements = Vec::new();
    for (path, method, operation) in contract::operations(&mut description) {
        let id = operation.operation_id.clone().unwrap_or_default();
        let method: Method = method.to_uppercase().parse().unwrap();
        let reply = harness
            .send(stranger.anonymous(call(method.clone(), &filled(path))))
            .await;
        let refused = reply.status == StatusCode::UNAUTHORIZED;
        let open = riffle_service::access(&id) == Access::Anyone;
        if refused == open {
            disagreements.push(format!("{method} {path} ({id}) answered {}", reply.status));
        }
    }
    assert!(
        disagreements.is_empty(),
        "these operations do not answer signed out as `riffle_service::access` says; a route \
         open to anyone is named in OPEN in service/crates/app/src/lib.rs:\n{}",
        disagreements.join("\n")
    );
}

#[tokio::test]
async fn every_operation_has_a_name_of_its_own() {
    let mut description = riffle_service::description();
    let mut seen = std::collections::BTreeSet::new();
    let mut repeated = Vec::new();
    for (path, _, operation) in contract::operations(&mut description) {
        let id = operation.operation_id.clone().unwrap_or_default();
        if id.is_empty() || !seen.insert(id.clone()) {
            repeated.push(format!("{path}: {id:?}"));
        }
    }
    assert!(
        repeated.is_empty(),
        "operation ids repeated or missing: {repeated:?}"
    );
}

#[tokio::test]
async fn every_answer_names_its_request_and_carries_the_headers_that_keep_a_browser_safe() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let reply = harness.send(get("/v1/health")).await.expect(StatusCode::OK);
    let id = reply.headers["x-request-id"].to_str().unwrap().to_owned();
    assert_eq!(id.len(), 32, "{id}");
    for (name, value) in [
        ("x-content-type-options", "nosniff"),
        (
            "content-security-policy",
            "default-src 'none'; frame-ancestors 'none'",
        ),
        ("referrer-policy", "no-referrer"),
        (
            "strict-transport-security",
            "max-age=31536000; includeSubDomains",
        ),
        ("access-control-allow-origin", "*"),
    ] {
        assert_eq!(reply.headers[name], value, "{name}");
    }

    let parent = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
    let refusal = harness
        .send(get("/v1/nothing/here").header("traceparent", parent))
        .await
        .refused(StatusCode::NOT_FOUND, "request.not_found");
    assert_eq!(
        refusal.headers["x-request-id"],
        "4bf92f3577b34da6a3ce929d0e0e4736"
    );
    assert_eq!(
        refusal.body["params"]["request_id"],
        "4bf92f3577b34da6a3ce929d0e0e4736"
    );

    // What a signed-in caller reads is theirs: no other site's page may read it, and no cache
    // may keep it.
    let person = harness.person().await;
    let own = harness
        .send(person.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
    assert_eq!(own.headers[header::CACHE_CONTROL], "no-store");
    assert!(!own.headers.contains_key("access-control-allow-origin"));
}

#[tokio::test]
async fn a_body_larger_than_its_routes_budget_is_refused_before_the_route_runs() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let padded = |bytes: usize| json!({ "purpose": "miss_report", "pad": "x".repeat(bytes) });
    harness
        .send(person.signed(post("/v1/accounts/consents", padded(BODY_MOST))))
        .await
        .refused(StatusCode::PAYLOAD_TOO_LARGE, "request.body_too_large");

    // A push to sync may be larger, and is judged on what it holds.
    let push = format!("/v1/sync/{}/changes", person.user);
    let reply = harness
        .send(person.signed(post(&push, padded(BODY_MOST))))
        .await;
    assert_ne!(
        reply.status,
        StatusCode::PAYLOAD_TOO_LARGE,
        "{}",
        reply.body
    );
}

#[tokio::test]
async fn a_request_with_the_reserved_key_header_is_served_as_one_without_it() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let stranger = Person::stranger();
    for path in ["/v1/catalog/games", "/v1/search/mtg/items?q=t:creature"] {
        let without = harness.send(stranger.anonymous(get(path))).await;
        let with = harness
            .send(stranger.anonymous(get(path).header(RESERVED_KEY, "rfk_not-a-key")))
            .await;
        assert_eq!(answer(&with), answer(&without));
    }
    let without = harness.send(person.signed(get("/v1/accounts/me"))).await;
    let with = harness
        .send(person.signed(get("/v1/accounts/me").header(RESERVED_KEY, "rfk_not-a-key")))
        .await;
    assert_eq!(answer(&with), answer(&without));
}

/// A reply's status and body, without the id of the request it answered.
fn answer(reply: &crate::harness::Reply) -> (StatusCode, serde_json::Value) {
    let mut body = reply.body.clone();
    if let Some(params) = body
        .get_mut("params")
        .and_then(|params| params.as_object_mut())
    {
        params.remove("request_id");
    }
    (reply.status, body)
}

#[tokio::test]
async fn requests_at_the_end_of_one_window_still_count_at_the_start_of_the_next() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let limiter = Limiter::new(Postgres(harness.role(&db::runtime_role("accounts"))));
    let limit = Limit::per_minute("boundary", 20);
    let mut admin = harness.database.admin().await;
    sqlx::query(
        "INSERT INTO accounts.rate_counters (subject, window_start, count) \
         VALUES ('boundary:spent', to_timestamp(floor(extract(epoch FROM now()) / 60) * 60 - 60), 1000000)",
    )
    .execute(&mut admin)
    .await
    .unwrap();

    let refused = limiter.check(&limit, "spent").await.unwrap_err();
    assert_eq!(refused.code, "request.rate_limited");
    let fresh = limiter
        .check(&limit, "fresh")
        .await
        .expect("a subject with no requests before has its whole limit");
    assert_eq!(fresh.remaining, 19);
}

#[tokio::test]
async fn a_caller_nobody_signed_in_is_held_to_a_limit_per_address() {
    let Some(harness) = Harness::with(|config| {
        config.anonymous = Limit::per_minute("anonymous", 2);
    })
    .await
    else {
        return;
    };
    let (first, second) = (Person::stranger(), Person::stranger());
    for _v in 0..2 {
        let reply = harness
            .send(first.anonymous(get("/v1/catalog/games")))
            .await;
        assert_ne!(
            reply.status,
            StatusCode::TOO_MANY_REQUESTS,
            "{}",
            reply.body
        );
    }
    harness
        .send(first.anonymous(get("/v1/catalog/games")))
        .await
        .refused(StatusCode::TOO_MANY_REQUESTS, "request.rate_limited");
    let other = harness
        .send(second.anonymous(get("/v1/catalog/games")))
        .await;
    assert_ne!(
        other.status,
        StatusCode::TOO_MANY_REQUESTS,
        "{}",
        other.body
    );
}

#[tokio::test]
async fn the_same_write_sent_twice_with_one_key_changes_the_data_once() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let actor = Actor {
        user: person.user,
        space: SpaceId(person.user.0),
        trust: TrustLevel::NEW,
        staff: false,
        via: Via::Session {
            session_id: Uuid::nil(),
            passkey: false,
        },
        authenticated_at: OffsetDateTime::now_utc(),
    };
    let accounts = harness.role(&db::runtime_role("accounts"));
    let grant = json!({ "purpose": "miss_report", "text_version": "2026-12" });
    let send = |key: &'static str, body: serde_json::Value| {
        let (accounts, actor) = (accounts.clone(), actor.clone());
        async move {
            let (mut parts, ()) = axum::http::Request::post("/v1/accounts/consents")
                .header(idempotency::HEADER, key)
                .body(())
                .unwrap()
                .into_parts();
            let key = idempotency::Key::from_request_parts(&mut parts, &()).await?;
            let mut tx = accounts.acting_as(&actor).await?;
            let user = actor.user;
            let answer = idempotency::once(
                &mut tx,
                &actor,
                &key,
                body,
                StatusCode::CREATED,
                move |tx, grant| {
                    Box::pin(async move {
                        let consent_id: Uuid = sqlx::query_scalar(
                            "INSERT INTO consents (consent_id, user_id, purpose, text_version) \
                         VALUES ($1, $2, $3, $4) RETURNING consent_id",
                        )
                        .bind(Uuid::now_v7())
                        .bind(user.0)
                        .bind(grant["purpose"].as_str())
                        .bind(grant["text_version"].as_str())
                        .fetch_one(&mut **tx)
                        .await?;
                        Ok(json!({ "consent_id": consent_id }))
                    })
                },
            )
            .await?;
            tx.commit().await?;
            Ok::<_, Problem>(answer)
        }
    };

    let first = send("grant-1", grant.clone())
        .await
        .expect("the first write is done");
    let again = send("grant-1", grant.clone())
        .await
        .expect("the second is answered");
    assert_eq!(first.status(), StatusCode::CREATED);
    assert_eq!(again.status(), StatusCode::CREATED);
    let (first, again) = (body_of(first).await, body_of(again).await);
    assert_eq!(first, again);

    let mut admin = harness.database.admin().await;
    let stored: i64 =
        sqlx::query_scalar("SELECT count(*) FROM accounts.consents WHERE user_id = $1")
            .bind(person.user.0)
            .fetch_one(&mut admin)
            .await
            .unwrap();
    assert_eq!(stored, 1);

    let other = json!({ "purpose": "miss_report", "text_version": "2027-01" });
    let reused = send("grant-1", other).await.unwrap_err();
    assert_eq!(reused.code, "request.idempotency_key_reused");
}

async fn body_of(response: axum::response::Response) -> serde_json::Value {
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

#[tokio::test]
async fn a_refusal_by_the_database_is_answered_by_what_it_means_for_the_caller() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let mut admin = harness.database.admin().await;
    for setup in [
        "CREATE TEMP TABLE parents (id int PRIMARY KEY)",
        "CREATE TEMP TABLE probes (id int PRIMARY KEY, short varchar(2), \
         positive int CHECK (positive > 0), parent int REFERENCES parents)",
        "INSERT INTO probes VALUES (1, 'ab', 1, NULL)",
    ] {
        sqlx::query(setup).execute(&mut admin).await.unwrap();
    }
    let refused = async |admin: &mut sqlx::PgConnection, statement: &'static str| {
        let error = sqlx::query(statement).execute(admin).await.unwrap_err();
        let problem = Problem::from(error);
        (problem.status, problem.code.clone())
    };
    let invalid = (422, "request.value_invalid".to_owned());
    for (statement, expected) in [
        (
            "INSERT INTO probes VALUES (1, 'ab', 1, NULL)",
            (409, "request.conflict".to_owned()),
        ),
        (
            "INSERT INTO probes VALUES (2, 'abc', 1, NULL)",
            invalid.clone(),
        ),
        (
            "INSERT INTO probes VALUES (3, 'ab', 0, NULL)",
            invalid.clone(),
        ),
        ("SELECT 'many'::int", invalid.clone()),
        (
            "INSERT INTO probes VALUES (4, 'ab', 1, 9)",
            (422, "request.reference_unknown".to_owned()),
        ),
    ] {
        assert_eq!(
            refused(&mut admin, statement).await,
            expected,
            "{statement}"
        );
    }

    sqlx::query("SET statement_timeout = '10ms'")
        .execute(&mut admin)
        .await
        .unwrap();
    assert_eq!(
        refused(&mut admin, "SELECT pg_sleep(1)").await,
        (503, "request.too_slow".to_owned())
    );

    // Row-level security refuses a row written in another account's name as if nothing
    // were there.
    for setup in [
        "RESET statement_timeout",
        "SET ROLE riffle_accounts",
        "SELECT set_config('riffle.user_id', '0190d3f4-1e2a-7000-8000-000000000001', false)",
    ] {
        sqlx::query(setup).execute(&mut admin).await.unwrap();
    }
    let elsewhere = "INSERT INTO accounts.consents (consent_id, user_id, purpose, text_version) \
                     VALUES (gen_random_uuid(), '0190d3f4-1e2a-7000-8000-000000000002', 'miss_report', '2026-12')";
    assert_eq!(
        refused(&mut admin, elsewhere).await,
        (404, "request.not_found".to_owned())
    );
}

#[test]
fn no_feature_flag_is_kept_longer_than_a_flag_may_be() {
    let today = OffsetDateTime::now_utc().date();
    let overdue =
        riffle_service_flags::overdue(riffle_service::FLAGS, today, riffle_service_flags::OLDEST);
    assert!(
        overdue.is_empty(),
        "switch these fully on and remove them: {overdue:?}"
    );
    let mut names: Vec<_> = riffle_service::FLAGS.iter().map(|flag| flag.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(
        names.len(),
        riffle_service::FLAGS.len(),
        "two flags share a name"
    );
}

#[tokio::test]
async fn a_change_sent_by_another_sites_page_is_refused_and_a_read_is_not() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let person = harness.person().await;
    let grant = json!({ "purpose": "miss_report", "text_version": "2026-12" });

    let from_elsewhere = person
        .signed(post("/v1/accounts/consents", grant.clone()))
        .header("sec-fetch-site", "cross-site");
    harness
        .send(from_elsewhere)
        .await
        .refused(StatusCode::FORBIDDEN, "request.cross_origin");
    let old_browser = person
        .signed(post("/v1/accounts/consents", grant.clone()))
        .without("sec-fetch-site")
        .header("origin", "https://elsewhere.test");
    harness
        .send(old_browser)
        .await
        .refused(StatusCode::FORBIDDEN, "request.cross_origin");
    let no_page_but_a_cookie = person
        .signed(delete("/v1/accounts/consents/miss_report"))
        .without("sec-fetch-site");
    harness
        .send(no_page_but_a_cookie)
        .await
        .refused(StatusCode::FORBIDDEN, "request.cross_origin");

    let read = person
        .signed(get("/v1/accounts/consents"))
        .header("sec-fetch-site", "cross-site");
    harness.send(read).await.expect(StatusCode::OK);
    let own_page = person
        .signed(post("/v1/accounts/consents", grant))
        .header("origin", crate::harness::ORIGIN);
    harness
        .send(own_page.without("sec-fetch-site"))
        .await
        .expect(StatusCode::OK);
}

#[tokio::test]
async fn a_signed_in_caller_is_held_to_each_areas_budget_and_told_what_is_left() {
    let Some(harness) = Harness::with(|config| {
        config.read = Limit::per_minute("read", 3);
        config.write = Limit::per_minute("write", 1);
    })
    .await
    else {
        return;
    };
    let person = harness.person().await;

    for remaining in (0..3).rev() {
        let reply = harness
            .send(person.signed(get("/v1/accounts/me")))
            .await
            .expect(StatusCode::OK);
        assert_eq!(reply.headers["ratelimit-limit"], "3");
        assert_eq!(
            reply.headers["ratelimit-remaining"],
            remaining.to_string().as_str()
        );
    }
    let refused = harness.send(person.signed(get("/v1/accounts/me"))).await;
    let refused = refused.refused(StatusCode::TOO_MANY_REQUESTS, "request.rate_limited");
    let retry_after: u64 = refused.headers[header::RETRY_AFTER]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!((1..=60).contains(&retry_after), "{retry_after}");

    // Each area keeps its own count, and changes are counted apart from reads.
    harness
        .send(person.signed(get("/v1/moderation/blocks")))
        .await
        .expect(StatusCode::OK);
    let other = harness.person().await;
    let path = format!("/v1/moderation/blocks/{}", other.user);
    harness
        .send(person.signed(crate::harness::put(&path, json!(null))))
        .await
        .expect(StatusCode::NO_CONTENT);
    harness
        .send(person.signed(delete(&path)))
        .await
        .refused(StatusCode::TOO_MANY_REQUESTS, "request.rate_limited");

    // Someone else is counted on their own.
    harness
        .send(other.signed(get("/v1/accounts/me")))
        .await
        .expect(StatusCode::OK);
}

#[tokio::test]
async fn the_published_description_is_the_one_the_code_generates() {
    let Some(harness) = Harness::start().await else {
        return;
    };
    let generated = riffle_service::description();
    let committed = std::fs::read_to_string(service_root().join("contracts/openapi.yaml"))
        .expect("the description is committed");
    assert!(
        generated.to_yaml().expect("the description is YAML") == committed,
        "service/contracts/openapi.yaml is out of date: run `cargo run -p riffle-service -- openapi > service/contracts/openapi.yaml`"
    );

    // A copy names its own address in `servers`, and is otherwise described the same.
    let mut served = harness
        .send(get("/v1/openapi.json"))
        .await
        .expect(StatusCode::OK)
        .body;
    let expected = serde_json::to_value(&generated).unwrap();
    assert_eq!(served["servers"], json!([{ "url": ORIGIN }]));
    served["servers"] = expected["servers"].clone();
    assert_eq!(served, expected);
}

#[tokio::test]
async fn no_two_areas_give_one_schema_name_to_different_shapes() {
    let mut named = BTreeMap::new();
    let mut clashes = Vec::new();
    for (area, description) in riffle_service::area_descriptions() {
        let schemas = description
            .components
            .map(|c| c.schemas)
            .unwrap_or_default();
        for (name, schema) in schemas {
            let shape = serde_json::to_value(schema).unwrap();
            match named.get(&name) {
                Some((first, seen)) if *seen != shape => {
                    clashes.push(format!("{name} ({first} and {area})"));
                }
                Some(_) => {}
                None => {
                    named.insert(name, (area, shape));
                }
            }
        }
    }
    assert!(
        clashes.is_empty(),
        "two areas give these schema names different shapes: {}",
        clashes.join("; ")
    );
}

#[tokio::test]
async fn every_route_in_the_description_answers_a_refusal_as_a_problem_document() {
    let generated = riffle_service::description();
    for (path, item) in &generated.paths.paths {
        let operations = [&item.get, &item.put, &item.post, &item.delete, &item.patch];
        for operation in operations.into_iter().flatten() {
            let refusal = operation.responses.responses.get("default");
            assert!(refusal.is_some(), "{path} does not describe its refusals");
        }
    }
}
