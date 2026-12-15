//! Builds the window's settings into the program, and names the only commands a page may
//! call, so that each window can be given just the ones it needs.

const COMMANDS: &[&str] = &[
    "view",
    "overlay",
    "guess",
    "set_tournament_mode",
    "set_log",
    "download",
    "download_held_log",
];

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(COMMANDS);
    let attributes = tauri_build::Attributes::new().app_manifest(manifest);
    tauri_build::try_build(attributes).expect("the window's settings are read");
}
