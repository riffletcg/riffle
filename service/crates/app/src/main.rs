//! The service's one program: `riffle-service <command>`.

use std::net::SocketAddr;
use std::process::ExitCode;
use std::time::Duration;

use riffle_service::{Config, INSTALLS, Seams, Service, areas, description};
use riffle_service_kernel::db;
use sqlx::{ConnectOptions, Connection};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const USAGE: &str = "\
usage: riffle-service <command>

  serve                    Serve requests, deliver events, and sweep what has expired.
  bootstrap                Make the roles and schemas, as the superuser that
                           RIFFLE_SERVICE_DATABASE_ADMIN_URL names. Passwords are not set.
  migrate                  Run every area's migrations.
  load-release [version]   Load every dataset the service serves from RIFFLE_SERVICE_RELEASES:
                           the version named, or each dataset's latest.
  reapply-erasures         Erase again every account in the erasure log, after a restore.
  staff grant <email>      Let an account use the staff routes.
  staff revoke <email>     Take that away.
  openapi                  Print the description of the routes, as YAML.
  health                   Ask the copy listening on this machine whether it is up.
";

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .json()
        .with_writer(std::io::stderr)
        .init();
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    match run(&arguments).await {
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
                .open()?;
            let service = Service::build(&config, Seams::quiet(&config)?)?;
            let loaded = service
                .load_releases(&*releases, version.first().copied())
                .await
                .map_err(told)?;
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

async fn serve(config: Config) -> Result<(), String> {
    let service = Service::build(&config, Seams::configured(&config).await?)?;
    let (routes, _) = service.router();

    let relay = service.relay();
    tokio::spawn(async move { relay.run(Duration::from_secs(1)).await });
    let sweeper = service.clone();
    tokio::spawn(async move {
        let mut hourly = tokio::time::interval(Duration::from_secs(3600));
        loop {
            hourly.tick().await;
            if let Err(problem) = sweeper.sweep().await {
                tracing::error!(?problem, "the sweep failed and is tried again in an hour");
            }
        }
    });

    let listener = tokio::net::TcpListener::bind(config.listen)
        .await
        .map_err(|error| format!("{}: {error}", config.listen))?;
    tracing::info!(address = %config.listen, "serving");
    axum::serve(
        listener,
        routes.into_make_service_with_connect_info::<SocketAddr>(),
    )
    .with_graceful_shutdown(async {
        let mut ended = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("the program can hear that it is being stopped");
        tokio::select! {
            _ = ended.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    })
    .await
    .map_err(|error| error.to_string())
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
