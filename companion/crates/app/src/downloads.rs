//! Files the pages offer the person, such as their matches or a held log.
//!
//! A page offers a file as a link to data it made itself (a `blob:` address). Left alone,
//! each system's web view saves it in the Downloads folder without a word. A desktop
//! program asks where to save instead, so the web view writes the file to a private
//! staging place, and when it has finished the person chooses where it goes, or that it
//! goes nowhere, and the staged copy is removed either way.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use tauri::webview::DownloadEvent;
use tauri::{Manager, Url, Webview};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use crate::{held, tell};

/// A file being written by the web view: where it is staged, and the name the page gave it.
struct Staged {
    path: PathBuf,
    name: String,
}

/// Whether a download is a file the page made itself. Anything else, such as an address
/// on the internet, is refused, so that a page never fetches through a download.
fn made_by_the_page(url: &Url) -> bool {
    matches!(url.scheme(), "blob" | "data")
}

/// A new place to stage a download in a folder of the program's own, unique to this run.
fn staging(folder: &Path) -> PathBuf {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    folder.join(format!("{}-{count}.download", std::process::id()))
}

/// Put a staged file where the person chose, and remove the staged copy. A copy rather
/// than a rename, since the chosen place may be on another disk.
fn deliver(staged: &Path, chosen: &Path) -> io::Result<()> {
    let copied = fs::copy(staged, chosen).map(drop);
    let _ = fs::remove_file(staged);
    copied
}

/// Ask where a finished download goes, and put it there.
fn ask(webview: &Webview, staged: Staged) {
    let app = webview.app_handle().clone();
    let mut dialog = app.dialog().file().set_file_name(&staged.name);
    if let Ok(downloads) = app.path().download_dir() {
        dialog = dialog.set_directory(downloads);
    }
    dialog.save_file(move |chosen| {
        let chosen = chosen.and_then(|chosen| chosen.into_path().ok());
        match chosen {
            Some(chosen) => {
                if let Err(error) = deliver(&staged.path, &chosen) {
                    let message = format!("{} could not be saved: {error}", chosen.display());
                    tell(&app, message, MessageDialogKind::Error);
                }
            }
            None => {
                let _ = fs::remove_file(&staged.path);
            }
        }
    });
}

/// The main window's handler of downloads.
pub fn handler() -> impl Fn(Webview, DownloadEvent<'_>) -> bool + Send + Sync + 'static {
    let downloading: Mutex<BTreeMap<Url, Staged>> = Mutex::default();
    move |webview, event| match event {
        DownloadEvent::Requested { url, destination } => {
            // The program's cache folder is its own, where no other account can put a
            // file in the way.
            let folder = webview.app_handle().path().app_cache_dir().ok();
            let folder = folder.filter(|folder| fs::create_dir_all(folder).is_ok());
            match folder {
                Some(folder) if made_by_the_page(&url) => {
                    // The web view suggests a path in the Downloads folder named as the
                    // page asked; the name is kept for the person's choice.
                    let name = destination.file_name().map_or_else(
                        || "download".to_owned(),
                        |name| name.to_string_lossy().into_owned(),
                    );
                    let path = staging(&folder);
                    destination.clone_from(&path);
                    held(&downloading).insert(url, Staged { path, name });
                    true
                }
                _ => false,
            }
        }
        DownloadEvent::Finished { url, success, .. } => {
            if let Some(staged) = held(&downloading).remove(&url) {
                if success {
                    ask(&webview, staged);
                } else {
                    let _ = fs::remove_file(&staged.path);
                    let message = format!("{} could not be downloaded.", staged.name);
                    tell(webview.app_handle(), message, MessageDialogKind::Error);
                }
            }
            true
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_file_the_page_made_is_downloaded() {
        let url = |text: &str| Url::parse(text).unwrap();
        assert!(made_by_the_page(&url("blob:tauri://localhost/5d1c")));
        assert!(made_by_the_page(&url("blob:http://tauri.localhost/5d1c")));
        assert!(made_by_the_page(&url("data:text/plain,a")));
        assert!(!made_by_the_page(&url("https://example.com/matches.json")));
        assert!(!made_by_the_page(&url("file:///etc/passwd")));
    }

    #[test]
    fn a_delivered_file_is_where_the_person_chose_and_its_staged_copy_is_gone() {
        let staged = staging(&std::env::temp_dir());
        let chosen = staging(&std::env::temp_dir()).with_extension("json");
        fs::write(&staged, "[]").unwrap();
        deliver(&staged, &chosen).unwrap();
        assert_eq!(fs::read_to_string(&chosen).unwrap(), "[]");
        assert!(!staged.exists());
        fs::remove_file(chosen).unwrap();
    }
}
