//! What keeps the program from reaching anything but its own pages, its own folder, the
//! logs it is allowed to read, and the release page it updates from.
//!
//! The library sends nothing unless the person chose to share, which its own tests hold.
//! These tests hold the rest: the program's code names no socket, its crates depend only
//! on what is listed here, its pages are held to a policy that reaches nothing but the
//! program, each window may ask the program only for what it shows, and the updater asks
//! only the release page and installs only what the release key signed.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

/// The companion's folder.
fn companion() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &str) -> String {
    let path = companion().join(path);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn settings(path: &str) -> Value {
    serde_json::from_str(&read(path)).unwrap_or_else(|error| panic!("{path}: {error}"))
}

/// Every Rust file under a folder of the companion.
fn sources(folder: &str, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(companion().join(folder)).expect("the folder is listed") {
        let path = entry.expect("the folder is listed").path();
        let inside = path
            .strip_prefix(companion())
            .expect("it is in the companion");
        if path.is_dir() {
            sources(&inside.to_string_lossy(), found);
        } else if path.extension().is_some_and(|kind| kind == "rs") {
            found.push(inside.to_owned());
        }
    }
}

/// The crates a manifest names, in every table of dependencies.
fn dependencies(manifest: &str) -> BTreeSet<String> {
    let mut named = BTreeSet::new();
    let mut listing = false;
    for line in read(manifest).lines() {
        if line.starts_with('[') {
            listing = line.ends_with("dependencies]");
        } else if listing && line.starts_with(|first: char| first.is_ascii_alphabetic()) {
            let name = line.split(['.', ' ', '=']).next().unwrap_or_default();
            named.insert(name.to_owned());
        }
    }
    named
}

fn names(listed: &[&str]) -> BTreeSet<String> {
    listed.iter().map(|name| (*name).to_owned()).collect()
}

#[test]
fn the_programs_own_code_names_no_socket_and_no_library_that_opens_one() {
    let mut files = vec![PathBuf::from("crates/app/build.rs")];
    sources("crates/app/src", &mut files);
    sources("crates/companion/src", &mut files);
    assert!(files.len() > 8, "the sources were found: {files:?}");
    let forbidden = [
        "std::net",
        "TcpStream",
        "TcpListener",
        "UdpSocket",
        "UnixStream",
        "reqwest",
        "ureq",
        "hyper",
        "curl",
        "tungstenite",
    ];
    for file in files {
        let code = read(&file.to_string_lossy());
        for name in forbidden {
            assert!(!code.contains(name), "{} names {name}", file.display());
        }
    }
}

#[test]
fn the_programs_crates_depend_only_on_what_is_listed_here() {
    // A new dependency is weighed here before it is added: none may open a connection, and
    // no plugin of the window toolkit that reaches a network or starts a program is among
    // them, with one exception, the updater, which the last test holds to the release
    // page. Of the other plugins, the dialogs ask where to save a download and show
    // messages; the single instance finds a running copy through the system (a named
    // mutex on Windows, the session bus on Linux, a socket file on a Mac); and the window
    // state keeps the main window's size and place in a file the window lists. Rustix,
    // which the updater already builds on, turns core dumps off on Linux and macOS; on
    // Windows, windows and webview2-com, which the toolkit already builds on, keep the heap
    // out of error reports and find the web view's crash dumps to remove them. The library's
    // winapi-util reads the number Windows gives a log file.
    assert_eq!(
        dependencies("crates/companion/Cargo.toml"),
        names(&[
            "riffle-core-api",
            "riffle-core-imports",
            "riffle-core-math",
            "riffle-core-store",
            "serde",
            "serde_json",
            "sha2",
            "tempfile",
            "winapi-util",
        ])
    );
    assert_eq!(
        dependencies("crates/app/Cargo.toml"),
        names(&[
            "riffle-companion",
            "rustix",
            "serde_json",
            "tauri",
            "tauri-build",
            "tauri-plugin-dialog",
            "tauri-plugin-single-instance",
            "tauri-plugin-updater",
            "tauri-plugin-window-state",
            "webview2-com",
            "windows",
        ])
    );
}

#[test]
fn the_pages_are_held_to_a_policy_that_reaches_only_the_program() {
    let settings = settings("crates/app/tauri.conf.json");
    let security = &settings["app"]["security"];
    let policy = security["csp"].as_object().expect("a policy is set");
    assert_eq!(policy["default-src"], "'none'");
    // The one thing a page may reach is the program behind it.
    assert_eq!(policy["connect-src"], "ipc: http://ipc.localhost");
    for (directive, sources) in policy {
        if directive != "connect-src" {
            assert!(
                sources == "'self'" || sources == "'none'",
                "{directive} allows {sources}"
            );
        }
    }
    let only_these = names(&["csp", "capabilities"]);
    let set: BTreeSet<String> = security.as_object().unwrap().keys().cloned().collect();
    assert_eq!(
        set, only_these,
        "no other security setting loosens the policy"
    );
    assert_ne!(settings["app"]["withGlobalTauri"], true);

    // Every page is a file the program carries.
    assert_eq!(settings["build"]["frontendDist"], "../../ui/dist");
    for window in settings["app"]["windows"]
        .as_array()
        .expect("a window is set")
    {
        let page = window["url"].as_str().expect("the window names its page");
        assert!(!page.contains(':'), "{page} is not a file of the program");
    }
    // The program for working on the pages loads them from this computer and nowhere else.
    let development = settings["build"]["devUrl"].as_str().unwrap_or_default();
    assert!(
        development.starts_with("http://localhost:"),
        "{development}"
    );
}

#[test]
fn each_window_may_ask_the_program_only_for_what_it_shows() {
    let listens = ["core:event:allow-listen", "core:event:allow-unlisten"];
    let main = settings("crates/app/capabilities/main.json");
    let overlay = settings("crates/app/capabilities/overlay.json");
    assert_eq!(main["windows"], json!(["main"]));
    assert_eq!(
        main["permissions"],
        json!([
            "allow-view",
            "allow-set-tournament-mode",
            "allow-set-log",
            "allow-download",
            "allow-download-held-log",
            listens[0],
            listens[1]
        ])
    );
    assert_eq!(overlay["windows"], json!(["overlay"]));
    assert_eq!(
        overlay["permissions"],
        json!(["allow-overlay", "allow-guess", listens[0], listens[1]])
    );
    for capability in [&main, &overlay] {
        assert!(capability.get("remote").is_none(), "no page from elsewhere");
    }
    let used = &settings("crates/app/tauri.conf.json")["app"]["security"]["capabilities"];
    assert_eq!(used, &json!(["main", "overlay"]));
}

#[test]
fn the_updater_asks_only_the_release_page_and_installs_only_what_the_release_key_signed() {
    let settings = settings("crates/app/tauri.conf.json");
    let updater = settings["plugins"]["updater"]
        .as_object()
        .expect("the updater is set");
    let endpoints = updater["endpoints"]
        .as_array()
        .expect("it names its endpoints");
    assert!(!endpoints.is_empty());
    for endpoint in endpoints {
        let endpoint = endpoint.as_str().unwrap_or_default();
        assert!(
            endpoint.starts_with("https://github.com/riffletcg/riffle/releases/"),
            "{endpoint}"
        );
    }
    // The public key's place is set, and its value is the release key's, which only its
    // holder adds; without it the program does not update itself at all.
    assert!(updater["pubkey"].is_string());
    // An update signed for an older version is refused, so a forged answer cannot turn the
    // program back to a version with a known fault.
    assert_eq!(updater["requireSignedVersion"], true);
    for loosened in [
        "dangerousInsecureTransportProtocol",
        "dangerousAcceptInvalidCerts",
        "dangerousAcceptInvalidHostnames",
        "allowDowngrades",
    ] {
        assert!(!updater.contains_key(loosened), "{loosened} is set");
    }
    // Every bundle is built with its update signed.
    assert_eq!(settings["bundle"]["createUpdaterArtifacts"], true);
}
