//! Prepares every area's queries against a real database, each as that area's own role.
//!
//! An area's queries are checked when the area is compiled. With a database to ask, each is
//! prepared as the area's runtime role, which can see only the area's own schema, so a query
//! on another area's tables does not build. What the database answered is saved beside the
//! area, in `.sqlx`, and a build with no database reads it from there.
//!
//! Run this after changing a migration or a query:
//!
//! ```text
//! cargo run -p riffle-service-testing --bin prepare-queries
//! ```
//!
//! With `--check` it changes nothing and fails if the saved answers are out of date.

use std::path::Path;
use std::process::{Command, ExitCode};

use riffle_service_kernel::areas::AREAS;
use riffle_service_kernel::db::{self, runtime_role};
use riffle_service_testing::{database, service_root};
use sqlx::migrate::Migrator;

#[tokio::main]
async fn main() -> ExitCode {
    let check = std::env::args().any(|argument| argument == "--check");
    let root = service_root().join("crates/areas");
    let built: Vec<&str> = AREAS
        .iter()
        .map(|area| area.name)
        .filter(|name| root.join(name).join("migrations").is_dir())
        .collect();

    let Some(scratch) = database("prepare", &built).await else {
        return ExitCode::FAILURE;
    };
    for area in &built {
        let migrator = Migrator::new(root.join(area).join("migrations"))
            .await
            .unwrap_or_else(|error| panic!("{area}'s migrations cannot be read: {error}"));
        db::migrate(&scratch.settings, area, &migrator)
            .await
            .unwrap_or_else(|error| panic!("{area}'s migrations failed: {error}"));
        println!("{area}: migrated");
    }

    let mut current = true;
    for area in &built {
        let folder = root.join(area);
        let saved = folder.join(".sqlx");
        let target = if check {
            folder.join("target-sqlx-check")
        } else {
            saved.clone()
        };
        std::fs::remove_dir_all(&target).ok();
        std::fs::create_dir_all(&target).expect("the folder for saved answers can be made");

        // The macros run again only when the source they are in is newer than its build.
        let library = folder.join("src/lib.rs");
        let source = std::fs::read(&library).expect("an area has a library");
        std::fs::write(&library, source).expect("an area's library can be written");

        let url = scratch
            .settings
            .url(&runtime_role(area))
            .expect("a scratch role has a password");
        let status = Command::new(env!("CARGO"))
            .args([
                "check",
                "--quiet",
                "--package",
                &format!("riffle-service-{area}"),
            ])
            .env(format!("RIFFLE_{}_DATABASE_URL", area.to_uppercase()), url)
            .env("SQLX_OFFLINE", "false")
            .env("SQLX_OFFLINE_DIR", &target)
            .status()
            .expect("cargo runs");
        if !status.success() {
            eprintln!("{area}: a query does not prepare as {}", runtime_role(area));
            return ExitCode::FAILURE;
        }
        if check {
            let same = same_files(&saved, &target);
            std::fs::remove_dir_all(&target).ok();
            println!(
                "{area}: saved answers are {}",
                if same { "current" } else { "out of date" }
            );
            current &= same;
        } else {
            println!("{area}: prepared as {}", runtime_role(area));
        }
    }
    if current {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

/// Whether two folders hold files of the same names and contents.
fn same_files(left: &Path, right: &Path) -> bool {
    let read = |folder: &Path| {
        let mut files: Vec<_> = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .map(|entry| {
                (
                    entry.file_name(),
                    std::fs::read(entry.path()).unwrap_or_default(),
                )
            })
            .collect();
        files.sort();
        files
    };
    read(left) == read(right)
}
