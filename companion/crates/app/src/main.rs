//! The window of Riffle's desktop companion.
//!
//! Everything the companion does is in its library. This program opens the windows, looks
//! at the logs once a second on a thread of its own, and hands the pages what the library
//! gives. It opens no connection to anything.
//!
//! `--window-proof` is for trying the two windows on a system without a game client: it
//! shows the overlay with made-up cards over whatever is on screen, and prints what the
//! system says about each window.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use riffle_companion::catalog::Named;
use riffle_companion::clients::{Client, System};
use riffle_companion::overlay::{DeckLine, Overlay};
use riffle_companion::permissions::Permissions;
use riffle_companion::{Companion, Folders, View, rest};
use serde_json::json;
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, State, WebviewUrl,
    WebviewWindowBuilder, WindowEvent,
};

/// How often the logs are looked at.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// The overlay's size and its distance from the screen's top right corner, in points.
const OVERLAY: (f64, f64) = (320.0, 480.0);
const MARGIN: f64 = 24.0;
const MAIN: &str = "main";
const OVERLAY_WINDOW: &str = "overlay";
/// Told to the pages when what they show may have changed.
const CHANGED: &str = "changed";

struct Shown {
    companion: Mutex<Companion>,
    proof: bool,
    /// How many times each page has asked for what it shows, which says for the window
    /// proof that the page loaded and its script ran.
    asked: [AtomicU32; 2],
}

impl Shown {
    fn asked(&self, window: &str) -> &AtomicU32 {
        &self.asked[usize::from(window == OVERLAY_WINDOW)]
    }
}

type Told<T> = Result<T, String>;

fn told<T>(result: riffle_companion::Result<T>) -> Told<T> {
    result.map_err(|error| error.to_string())
}

/// The time, in milliseconds since the start of 1970 in UTC.
fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| since.as_millis() as i64)
}

/// Made-up cards for trying the overlay window where no game is read.
fn proof_overlay() -> Overlay {
    let line = |card, copies, seen_by_now| DeckLine {
        card: Named {
            card,
            name: Some(format!("Made-up card {card}")),
        },
        copies,
        seen_by_now: Some(seen_by_now),
    };
    Overlay::Game {
        game: 1,
        turn: Some(5),
        on_the_play: Some(true),
        cards_seen: 9,
        deck: vec![line(1, 4, 0.4875), line(2, 24, 0.9912), line(3, 1, 0.15)],
        opponent: vec![Named {
            card: 4,
            name: None,
        }],
    }
}

fn overlay_now(shown: &Shown) -> Overlay {
    if shown.proof {
        proof_overlay()
    } else {
        shown.companion.lock().unwrap().overlay()
    }
}

/// Show the overlay window only while it has something to show, and tell the pages.
fn refresh(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(OVERLAY_WINDOW) {
        let shows = overlay_now(&app.state::<Shown>()).shows();
        let _ = if shows { window.show() } else { window.hide() };
    }
    let _ = app.emit(CHANGED, ());
}

#[tauri::command]
fn view(shown: State<Shown>) -> Told<View> {
    shown.asked(MAIN).fetch_add(1, Ordering::Relaxed);
    told(shown.companion.lock().unwrap().view())
}

#[tauri::command]
fn overlay(shown: State<Shown>) -> Overlay {
    shown.asked(OVERLAY_WINDOW).fetch_add(1, Ordering::Relaxed);
    overlay_now(&shown)
}

#[tauri::command]
fn set_tournament_mode(app: AppHandle, shown: State<Shown>, on: bool) -> Told<()> {
    told(shown.companion.lock().unwrap().set_tournament_mode(on))?;
    refresh(&app);
    Ok(())
}

#[tauri::command]
fn set_log(app: AppHandle, shown: State<Shown>, client: Client, path: Option<PathBuf>) -> Told<()> {
    told(shown.companion.lock().unwrap().set_log(client, path))?;
    refresh(&app);
    Ok(())
}

/// Look at the logs for as long as the program runs.
fn follow(app: &AppHandle) {
    loop {
        let began = Instant::now();
        let stepped = app.state::<Shown>().companion.lock().unwrap().step(now());
        match stepped {
            Ok(false) => {}
            Ok(true) => refresh(app),
            Err(error) => {
                eprintln!("riffle-companion: {error}");
                refresh(app);
            }
        }
        thread::sleep(rest(LOOK_EVERY, began.elapsed()));
    }
}

/// The window that sits over the game: always on top, see-through, and never in the way
/// of a click, which goes to whatever is under it.
fn open_overlay(app: &AppHandle) -> tauri::Result<()> {
    let page = WebviewUrl::App("overlay.html".into());
    let window = WebviewWindowBuilder::new(app, OVERLAY_WINDOW, page)
        .title("Riffle Companion overlay")
        .inner_size(OVERLAY.0, OVERLAY.1)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .always_on_top(true)
        .visible_on_all_workspaces(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false)
        .visible(false)
        .build()?;
    window.set_ignore_cursor_events(true)?;
    if let Some(monitor) = window.primary_monitor()? {
        let screen: LogicalSize<f64> = monitor.size().to_logical(monitor.scale_factor());
        let corner = LogicalPosition::new(screen.width - OVERLAY.0 - MARGIN, MARGIN * 2.0);
        window.set_position(corner)?;
    }
    Ok(())
}

/// What the system says about each window, for the window proof.
fn report(app: &AppHandle) {
    let window = |label: &str| {
        let window = app.get_webview_window(label)?;
        let size = window.outer_size().ok()?;
        let position = window.outer_position().ok()?;
        Some(json!({
            "window": label,
            "page_asked": app.state::<Shown>().asked(label).load(Ordering::Relaxed),
            "visible": window.is_visible().ok(),
            "always_on_top": window.is_always_on_top().ok(),
            "decorated": window.is_decorated().ok(),
            "focused": window.is_focused().ok(),
            "scale_factor": window.scale_factor().ok(),
            "position": [position.x, position.y],
            "size": [size.width, size.height],
        }))
    };
    let windows: Vec<_> = [MAIN, OVERLAY_WINDOW]
        .into_iter()
        .filter_map(window)
        .collect();
    println!(
        "{}",
        json!({"system": System::current(), "windows": windows})
    );
}

fn open(app: &AppHandle, proof: bool) -> Result<(), Box<dyn std::error::Error>> {
    // The folder can be named, so that the companion can be tried beside a real one.
    let data = match std::env::var_os("RIFFLE_COMPANION_DATA") {
        Some(folder) => PathBuf::from(folder),
        None => app.path().app_data_dir()?,
    };
    let folders = Folders {
        home: app.path().home_dir()?,
        data,
    };
    // Signing in is not built, so there is no service to send to and nothing is sent.
    let companion = Companion::open(folders, System::current(), Permissions::built_in(), None)?;
    let overlays = proof || companion.may_overlay();
    app.manage(Shown {
        companion: Mutex::new(companion),
        proof,
        asked: Default::default(),
    });
    if overlays {
        open_overlay(app)?;
    }
    let follower = app.clone();
    thread::spawn(move || follow(&follower));
    if proof {
        let reporter = app.clone();
        thread::spawn(move || {
            thread::sleep(Duration::from_secs(3));
            refresh(&reporter);
            thread::sleep(Duration::from_secs(1));
            report(&reporter);
        });
    }
    Ok(())
}

fn main() {
    let proof = std::env::args().any(|argument| argument == "--window-proof");
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            view,
            overlay,
            set_tournament_mode,
            set_log
        ])
        .setup(move |app| open(app.handle(), proof))
        .on_window_event(|window, event| {
            // The overlay is no window a person can close, so the program ends with its
            // own window.
            if window.label() == MAIN && matches!(event, WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .run(tauri::generate_context!())
        .expect("the companion's window opens");
}
