//! The service's one program: `riffle-service <command>`.

use std::net::SocketAddr;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use riffle_service::{Config, INSTALLS, Seams, Service, areas, description};
use riffle_service_kernel::db;
use riffle_service_moderation::QUEUE_OBJECTIVE;
use riffle_service_outbox::Relay;
use riffle_service_telemetry::{Readings, Telemetry, traced};
use sqlx::{ConnectOptions, Connection};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::watch;
use tracing::field::Empty;

const USAGE: &str = "\
usage: riffle-service <command>

  serve                    Serve requests, deliver events, and sweep what has expired.
  bootstrap                Make the roles and schemas, as the superuser that
                           RIFFLE_SERVICE_DATABASE_ADMIN_URL names. Passwords are not set.
  migrate                  Run every area's migrations.
  load-release [version]   Load every public dataset the service serves from
                           RIFFLE_SERVICE_RELEASES: the version named, or each dataset's
                           latest; then, when RIFFLE_SERVICE_PRIVATE_RELEASES is set, the
                           newest players dataset on the private channel.
  reapply-erasures         Erase again every account in the erasure log, after a restore.
  staff grant <email>      Let an account use the staff routes.
  staff revoke <email>     Take that away.
  openapi                  Print the description of the routes, as YAML.
  health                   Ask the copy listening on this machine whether it is up.
";

/// How long the relay rests when nothing is due.
const RELAY_REST: Duration = Duration::from_secs(1);

/// How often what has expired is swept.
const SWEEP_EVERY: Duration = Duration::from_secs(3600);

/// How often the outbox's and the review queue's oldest ages are read: as often as measures
/// are sent to the collector.
const READ_EVERY: Duration = Duration::from_secs(60);

/// The longest the relay, the sweep, and the readings are given to finish the pass under way
/// once the service stops serving. A pass cut short loses nothing: an event is delivered
/// again after its lease, and an unfinished sweep's transaction is rolled back.
const DRAIN_MOST: Duration = Duration::from_secs(15);

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    // The health check runs every half minute and the description is read by people, so
    // neither sends anything to the collector.
    let telemetry = match arguments.as_slice() {
        ["health" | "openapi"] => Ok(Telemetry::log_only()),
        _ => Telemetry::from_env(),
    };
    let ran = telemetry.and_then(|telemetry| {
        telemetry.install()?;
        let ran = tokio::runtime::Runtime::new()
            .map_err(|error| error.to_string())
            .and_then(|runtime| runtime.block_on(run(&arguments)));
        // The runtime has stopped, so handing the last telemetry over blocks nothing.
        ran.and(telemetry.shutdown())
    });
    match ran {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("riffle-service: {error}");
            ExitCode::FAILURE
        }
    }
}

async fn run(arguments: &[&str]) -> Result<(), String> {
    match arguments {
        ["openapi"] => {
            print!(
                "{}",
                description().to_yaml().map_err(|error| error.to_string())?
            );
            Ok(())
        }
        ["health"] => health(&listen_address()?).await,
        ["bootstrap"] => bootstrap(&Config::from_env()?).await,
        ["migrate"] => migrate(&Config::from_env()?).await,
        ["serve"] => serve(Config::from_env()?).await,
        ["load-release", version @ ..] if version.len() <= 1 => {
            let config = Config::from_env()?;
            let releases = config
                .releases
                .as_ref()
                .ok_or("RIFFLE_SERVICE_RELEASES is not set")?
                .bucket()?;
            let service = Service::build(&config, Seams::quiet(&config)?)?;
            let mut loaded = service
                .load_releases(&releases, version.first().copied())
                .await
                .map_err(told)?;
            if let Some(private) = &config.private_releases {
                let bucket = private.bucket()?;
                let players = service.accounts.load_players(&bucket, None).await;
                loaded.push(players.map_err(told)?);
            }
            for loaded in loaded {
                println!(
                    "serving {} {} ({} rows; dropped {:?})",
                    loaded.dataset,
                    loaded.release,
                    loaded.rows.values().sum::<u64>(),
                    loaded.dropped
                );
            }
            Ok(())
        }
        ["reapply-erasures"] => {
            let config = Config::from_env()?;
            let erased = Service::build(&config, Seams::quiet(&config)?)?
                .accounts
                .reapply_erasures()
                .await
                .map_err(told)?;
            println!("erased {erased} accounts again");
            Ok(())
        }
        ["staff", change @ ("grant" | "revoke"), email] => {
            let config = Config::from_env()?;
            let service = Service::build(&config, Seams::quiet(&config)?)?;
            let found = service
                .accounts
                .set_staff(email, *change == "grant")
                .await
                .map_err(told)?;
            if found {
                Ok(())
            } else {
                Err(format!("no account has the address {email}"))
            }
        }
        _ => Err(USAGE.to_owned()),
    }
}

/// A refusal, as a line for the terminal.
fn told(problem: riffle_service_kernel::Problem) -> String {
    format!("{problem:?}")
}

async fn bootstrap(config: &Config) -> Result<(), String> {
    const ADMIN: &str = "RIFFLE_SERVICE_DATABASE_ADMIN_URL";
    let url = std::env::var(ADMIN).map_err(|_| format!("{ADMIN} is not set"))?;
    let options: sqlx::postgres::PgConnectOptions = url
        .parse()
        .map_err(|error| format!("{ADMIN} is not usable: {error}"))?;
    let mut admin = options
        .database(&config.database.name)
        .connect()
        .await
        .map_err(|error| error.to_string())?;
    let names: Vec<&str> = areas().iter().map(|(area, _)| *area).collect();
    db::bootstrap(&mut admin, &names, INSTALLS)
        .await
        .map_err(|error| error.to_string())?;
    admin.close().await.ok();
    println!(
        "made the roles and schemas of {}; set each role's password before migrating",
        names.join(", ")
    );
    Ok(())
}

async fn migrate(config: &Config) -> Result<(), String> {
    for (area, migrations) in areas() {
        db::migrate(&config.database, area, migrations)
            .await
            .map_err(|error| format!("{area}: {error}"))?;
        println!("{area}: migrated");
    }
    Ok(())
}

/// Serve requests, and alongside them deliver events, sweep, and take readings, until the
/// program is told to stop. Then stop taking requests, let those under way and each worker's
/// pass under way finish, and return.
async fn serve(config: Config) -> Result<(), String> {
    let service = Service::build(&config, Seams::configured(&config).await?)?;
    let (routes, _) = service.router();
    let listener = tokio::net::TcpListener::bind(config.listen)
        .await
        .map_err(|error| format!("{}: {error}", config.listen))?;

    let (stop, stopping) = watch::channel(false);
    let workers = [
        tokio::spawn(relay(service.relay(), stopping.clone())),
        tokio::spawn(sweep(service.clone(), stopping.clone())),
        tokio::spawn(read(service, stopping)),
    ];

    tracing::info!(address = %config.listen, "serving");
    let served = axum::serve(
        listener,
        routes.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async move {
        stopped().await;
        tracing::info!("stopping");
        stop.send_replace(true);
    })
    .await
    .map_err(|error| error.to_string());

    let drained = tokio::time::timeout(DRAIN_MOST, async {
        for worker in workers {
            worker.await.ok();
        }
    })
    .await;
    if drained.is_err() {
        tracing::warn!("work under way was cut short when the service stopped");
    }
    served
}

/// Wait until the program is asked to stop.
async fn stopped() {
    let mut ended = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        .expect("the program can hear that it is being stopped");
    tokio::select! {
        _ = ended.recv() => {}
        _ = tokio::signal::ctrl_c() => {}
    }
}

/// Run passes of some work until the service stops, resting after each for as long as the
/// pass asks. A pass under way when the service stops is finished, never cut short, and no
/// pass starts after.
async fn repeat<W, F>(mut stopping: watch::Receiver<bool>, mut pass: W)
where
    W: FnMut() -> F,
    F: Future<Output = Duration>,
{
    while !*stopping.borrow() {
        let rest = pass().await;
        tokio::select! {
            () = tokio::time::sleep(rest) => {}
            // Stopped, or the service that would say so has gone.
            _ = stopping.wait_for(|stopped| *stopped) => break,
        }
    }
}

/// Deliver every area's events, at once while any are due and after a rest when none are.
async fn relay(relay: Relay, stopping: watch::Receiver<bool>) {
    let relay = &relay;
    repeat(stopping, move || async move {
        match relay.deliver().await {
            Ok(0) => RELAY_REST,
            Ok(_) => Duration::ZERO,
            Err(error) => {
                tracing::error!(%error, "the relay could not read an outbox");
                RELAY_REST
            }
        }
    })
    .await;
}

/// Sweep what has expired every hour, each sweep its own trace.
async fn sweep(service: Service, stopping: watch::Receiver<bool>) {
    let readings = Readings::default();
    let (service, readings) = (&service, &readings);
    repeat(stopping, move || async move {
        let span = tracing::info_span!(
            target: "riffle::sweep",
            "sweep",
            otel.status_code = Empty,
            riffle.areas = Empty,
        );
        let swept = traced(span.clone(), service.sweep()).await;
        if let Err(problem) = &swept {
            span.record("otel.status_code", "error");
            tracing::error!(parent: &span, ?problem, "the sweep failed and is tried again in an hour");
        }
        readings.swept(swept.is_ok());
        SWEEP_EVERY
    })
    .await;
}

/// Read how long the oldest undelivered event and the oldest text waiting for review have
/// waited, and say in the log when the review queue passes its objective and when it is back
/// within it.
async fn read(service: Service, stopping: watch::Receiver<bool>) {
    let relay = service.relay();
    let readings = Readings::default();
    let late = AtomicBool::new(false);
    let (relay, readings, late, moderation) = (&relay, &readings, &late, &service.moderation);
    repeat(stopping, move || async move {
        match relay.oldest().await {
            Ok(waited) => readings.outbox_waited(waited),
            Err(error) => tracing::warn!(%error, "the outbox's oldest event could not be read"),
        }
        match moderation.oldest_waiting().await {
            Ok(waited) => {
                readings.queue_waited(waited);
                let now_late = waited.is_some_and(|waited| waited > QUEUE_OBJECTIVE);
                if late.swap(now_late, Ordering::Relaxed) != now_late {
                    if now_late {
                        tracing::warn!(
                            objective_days = QUEUE_OBJECTIVE.whole_days(),
                            "a text has waited for review past the objective"
                        );
                    } else {
                        tracing::info!("the review queue is back within its objective");
                    }
                }
            }
            Err(problem) => {
                tracing::warn!(?problem, "the review queue's oldest text could not be read")
            }
        }
        READ_EVERY
    })
    .await;
}

fn listen_address() -> Result<SocketAddr, String> {
    const LISTEN: &str = "RIFFLE_SERVICE_LISTEN";
    let listen = std::env::var(LISTEN).unwrap_or_else(|_| "0.0.0.0:8080".to_owned());
    let listen: SocketAddr = listen
        .parse()
        .map_err(|error| format!("{LISTEN} is not usable: {error}"))?;
    Ok(SocketAddr::from(([127, 0, 0, 1], listen.port())))
}

/// Ask the copy on this machine whether it is up, for a container's health check.
async fn health(address: &SocketAddr) -> Result<(), String> {
    let asked = async {
        let mut stream = tokio::net::TcpStream::connect(address).await?;
        let request = "GET /v1/health HTTP/1.1\r\nHost: localhost\r\nUser-Agent: riffle-service-health\r\n\
                       Accept: application/json\r\nConnection: close\r\n\r\n";
        stream.write_all(request.as_bytes()).await?;
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await?;
        Ok::<_, std::io::Error>(answer)
    };
    let answer = tokio::time::timeout(Duration::from_secs(3), asked)
        .await
        .map_err(|_| format!("{address} did not answer in time"))?
        .map_err(|error| format!("{address}: {error}"))?;
    let status = answer.lines().next().unwrap_or_default();
    if status.contains(" 200 ") {
        Ok(())
    } else {
        Err(format!("{address} answered {status:?}"))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicU32;

    use super::*;

    #[tokio::test]
    async fn a_pass_under_way_is_finished_when_the_service_stops_and_none_starts_after() {
        let (stop, stopping) = watch::channel(false);
        let (started, finished) = (Arc::new(AtomicU32::new(0)), Arc::new(AtomicU32::new(0)));
        let worker = tokio::spawn({
            let (started, finished) = (started.clone(), finished.clone());
            repeat(stopping, move || {
                let (started, finished) = (started.clone(), finished.clone());
                async move {
                    started.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    finished.fetch_add(1, Ordering::SeqCst);
                    Duration::ZERO
                }
            })
        });
        while started.load(Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }

        stop.send_replace(true);
        worker.await.unwrap();
        assert_eq!(started.load(Ordering::SeqCst), 1);
        assert_eq!(finished.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn a_rest_ends_as_soon_as_the_service_stops() {
        let (stop, stopping) = watch::channel(false);
        let worker = tokio::spawn(repeat(stopping, || async { SWEEP_EVERY }));
        tokio::task::yield_now().await;

        stop.send_replace(true);
        tokio::time::timeout(Duration::from_secs(5), worker)
            .await
            .expect("the worker stops without finishing its rest")
            .unwrap();
    }
}
