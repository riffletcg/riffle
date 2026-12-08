//! A measurement of the reads that must answer within 200 ms at the 95th percentile, with a
//! release at Magic's scale loaded: about a hundred thousand printings.
//!
//! It is ignored by a plain test run, since it takes a while and its numbers say something
//! only about the machine it runs on. Run it with
//! `cargo test -p riffle-service --test service load -- --ignored --nocapture`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use axum::http::StatusCode;
use riffle_service_limits::Limit;
use riffle_service_testing::release;
use tokio::task::JoinSet;

use crate::catalog::loaded_from;
use crate::harness::{Harness, Person, get};
use crate::social::{handle_of, public_person};

/// The objective, at the service.
const OBJECTIVE: Duration = Duration::from_millis(200);
/// Requests in flight at once, and in all, for each route.
const CONCURRENCY: usize = 8;
const REQUESTS: usize = 2_000;

/// The time below which a share of the sorted times fall, by the nearest rank.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a share of the count lies between zero and the count, and a float's cast saturates"
)]
fn percentile(sorted: &[Duration], share: f64) -> Duration {
    let rank = (share * sorted.len() as f64).ceil() as usize;
    sorted[rank.clamp(1, sorted.len()) - 1]
}

fn milliseconds(duration: Duration) -> f64 {
    duration.as_secs_f64() * 1000.0
}

/// Send `REQUESTS` reads of one path, `CONCURRENCY` at a time, and return their times sorted.
async fn measure(
    harness: &Arc<Harness>,
    person: &Arc<Person>,
    path: &str,
    signed: bool,
) -> Vec<Duration> {
    let mut workers = JoinSet::new();
    for _v in 0..CONCURRENCY {
        let (harness, person, path) = (harness.clone(), person.clone(), path.to_owned());
        workers.spawn(async move {
            let mut times = Vec::with_capacity(REQUESTS / CONCURRENCY);
            for _v in 0..REQUESTS / CONCURRENCY {
                let call = if signed {
                    person.signed(get(&path))
                } else {
                    person.anonymous(get(&path))
                };
                let started = Instant::now();
                let reply = harness.send(call).await;
                times.push(started.elapsed());
                assert_eq!(reply.status, StatusCode::OK, "{path}: {}", reply.body);
            }
            times
        });
    }
    let mut times: Vec<Duration> = workers.join_all().await.into_iter().flatten().collect();
    times.sort();
    times
}

#[tokio::test(flavor = "multi_thread", worker_threads = 8)]
#[ignore = "a measurement, run on purpose"]
async fn reads_answer_within_200_ms_at_the_95th_percentile() {
    let change = |config: &mut riffle_service::Config| {
        config.database.connections = 4;
        config.read = Limit::per_minute("read", 1_000_000);
        config.anonymous = Limit::per_minute("anonymous", 1_000_000);
    };
    let Some((harness, _store)) = loaded_from("load", release::at_scale().await, change).await
    else {
        return;
    };
    let harness = Arc::new(harness);
    let person = Arc::new(public_person(&harness).await);
    let routes = [
        (
            "catalog item",
            "/v1/catalog/games/mtg/items/lightning-bolt".to_owned(),
            false,
        ),
        (
            "catalog printings",
            "/v1/catalog/games/mtg/sets/lea/printings?page_size=50".to_owned(),
            false,
        ),
        (
            "item search",
            "/v1/search/mtg/items?q=t:creature+c:g".to_owned(),
            false,
        ),
        (
            "public profile",
            format!("/v1/social/profiles/{}", handle_of(&person)),
            false,
        ),
        ("own account", "/v1/accounts/me".to_owned(), true),
        ("own notices", "/v1/notifications".to_owned(), true),
        ("own sessions", "/v1/accounts/sessions".to_owned(), true),
    ];

    println!(
        "\nA laptop measurement: {REQUESTS} reads per route, {CONCURRENCY} at a time, in milliseconds."
    );
    println!("| Route | p50 | p95 | p99 | Slowest |");
    println!("|---|---:|---:|---:|---:|");
    let mut missed = Vec::new();
    for (name, path, signed) in &routes {
        // The first round warms the pools and the caches; only the second is counted.
        measure(&harness, &person, path, *signed).await;
        let times = measure(&harness, &person, path, *signed).await;
        let p95 = percentile(&times, 0.95);
        println!(
            "| {name} | {:.1} | {:.1} | {:.1} | {:.1} |",
            milliseconds(percentile(&times, 0.50)),
            milliseconds(p95),
            milliseconds(percentile(&times, 0.99)),
            milliseconds(times[times.len() - 1]),
        );
        if p95 >= OBJECTIVE {
            missed.push(*name);
        }
    }
    assert!(
        missed.is_empty(),
        "these reads missed the objective: {missed:?}"
    );
}
