//! Updates: a client's patch can break the companion, so a fixed version must reach
//! people the same day.
//!
//! The program asks the release page named in its settings whether a newer version
//! exists, when it starts and every few hours after, and when the person asks from the
//! menu. It fetches a newer version quietly and checks its signature against the public
//! key it carries, refusing one the release key did not sign or one signed for another
//! version, and installs it when the program ends, so that a game is never interrupted.

use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use tauri::async_runtime::block_on;
use tauri::{AppHandle, Manager};
use tauri_plugin_dialog::MessageDialogKind;
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::{held, tell};

/// How often a running program looks for a newer version.
const LOOK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);

/// A newer version, fetched and checked, waiting for the program to end.
struct Ready {
    update: Update,
    package: Vec<u8>,
}

#[derive(Default)]
pub struct Updates {
    ready: Mutex<Option<Ready>>,
    /// Held while looking, so that the menu and the timer never fetch the same version
    /// twice at once.
    looking: Mutex<()>,
}

/// Why this copy does not update itself, if it does not.
fn barred(app: &AppHandle) -> Option<&'static str> {
    let settings = app.config().plugins.0.get("updater");
    let key = settings.and_then(|updater| updater["pubkey"].as_str());
    if cfg!(debug_assertions) {
        Some("This copy is built for working on the companion, and does not update itself.")
    } else if std::env::var_os("FLATPAK_ID").is_some() {
        Some("Flatpak keeps this copy up to date.")
    } else if key.is_none_or(str::is_empty) {
        Some(
            "This copy was built without the key that checks updates, so it does not update itself.",
        )
    } else {
        None
    }
}

/// Look for a newer version, and fetch and check it. Gives the version that is ready to
/// install, if there is one.
fn look(app: &AppHandle) -> Result<Option<String>, tauri_plugin_updater::Error> {
    let updates = app.state::<Updates>();
    let _looking = held(&updates.looking);
    if let Some(ready) = held(&updates.ready).as_ref() {
        return Ok(Some(ready.update.version.clone()));
    }
    // The installer must not start the program again as it ends.
    let updater = app.updater_builder().restart_after_install(false).build()?;
    let Some(update) = block_on(updater.check())? else {
        return Ok(None);
    };
    let package = block_on(update.download(|_, _| {}, || {}))?;
    let version = update.version.clone();
    *held(&updates.ready) = Some(Ready { update, package });
    Ok(Some(version))
}

/// Look for a newer version now and every few hours after, until one is ready.
pub fn follow(app: &AppHandle) {
    if barred(app).is_none() {
        let app = app.clone();
        thread::spawn(move || {
            loop {
                match look(&app) {
                    Ok(Some(_)) => break,
                    Ok(None) => {}
                    Err(error) => eprintln!("riffle-companion: updates: {error}"),
                }
                thread::sleep(LOOK_EVERY);
            }
        });
    }
}

/// Look for a newer version because the person asked, and tell them what was found.
pub fn check_now(app: &AppHandle) {
    let app = app.clone();
    thread::spawn(move || {
        let found = match barred(&app) {
            Some(reason) => Ok(reason.to_owned()),
            None => look(&app).map(|ready| match ready {
                Some(version) => {
                    format!("Version {version} is ready, and is installed when you quit.")
                }
                None => "This is the newest version.".to_owned(),
            }),
        };
        let (message, kind) = match found {
            Ok(message) => (message, MessageDialogKind::Info),
            Err(error) => (
                format!("Updates could not be checked: {error}"),
                MessageDialogKind::Error,
            ),
        };
        tell(&app, message, kind);
    });
}

/// Install the version that is ready, as the program ends.
pub fn install(app: &AppHandle) {
    let ready = held(&app.state::<Updates>().ready).take();
    if let Some(ready) = ready
        && let Err(error) = ready.update.install(&ready.package)
    {
        eprintln!("riffle-companion: the update was not installed: {error}");
    }
}
