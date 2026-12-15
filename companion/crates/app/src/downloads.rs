//! Files the window offers the person, such as their matches or a held log.
//!
//! The program asks where to save a file and writes it there and nowhere else: until the
//! person chooses, its text is held in memory, so a file they decline, or a program that
//! stops before they answer, leaves nothing on the disk. The web view itself saves no
//! download at all.

use std::fs;
use std::path::Path;

use tauri::webview::DownloadEvent;
use tauri::{AppHandle, Manager, Webview};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};

use crate::tell;

/// Ask where a file goes, and write it there.
pub fn save_as(app: &AppHandle, name: &str, text: String) {
    let app = app.clone();
    let mut dialog = app.dialog().file().set_file_name(name);
    if let Ok(downloads) = app.path().download_dir() {
        dialog = dialog.set_directory(downloads);
    }
    dialog.save_file(move |chosen| {
        if let Some(chosen) = chosen.and_then(|chosen| chosen.into_path().ok())
            && let Err(error) = fs::write(&chosen, text)
        {
            let message = format!("{} could not be saved: {error}", chosen.display());
            tell(&app, message, MessageDialogKind::Error);
        }
    });
}

/// The main window's handler of downloads, which refuses every one, so that the web view
/// never writes a file of its own accord: left alone, each system's web view would save
/// it in the Downloads folder without a word.
pub fn refused(_: Webview, _: DownloadEvent<'_>) -> bool {
    false
}

/// Remove the downloads earlier versions staged in the program's cache folder, which
/// stayed there when the program stopped before the person chose where one went.
pub fn remove_staged(folder: &Path) {
    if let Ok(files) = fs::read_dir(folder) {
        for file in files.flatten() {
            let path = file.path();
            if path.extension().is_some_and(|kind| kind == "download") {
                let _ = fs::remove_file(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_an_earlier_version_staged_is_removed_and_nothing_else() {
        let folder = std::env::temp_dir().join(format!("riffle-staged-{}", std::process::id()));
        fs::create_dir_all(folder.join("WebKit")).unwrap();
        fs::write(folder.join("4242-0.download"), "[]").unwrap();
        fs::write(folder.join("other.json"), "{}").unwrap();
        remove_staged(&folder);
        let mut left: Vec<_> = fs::read_dir(&folder)
            .unwrap()
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(left, ["WebKit", "other.json"]);
        fs::remove_dir_all(folder).unwrap();
    }
}
