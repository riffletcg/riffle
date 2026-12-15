//! The window of Riffle's desktop companion.
//!
//! Everything the companion does is in its library. This program opens the windows, looks
//! at the logs once a second on a thread of its own, and hands the pages what the library
//! gives. The one connection it makes is the updater's: it asks the release page whether a
//! newer version exists, and installs one only after checking its signature.
//!
//! `--window-proof` is for trying the two windows on a system without a game client: it
//! shows the overlay with made-up cards over whatever is on screen, and prints what the
//! system says about each window.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod downloads;
mod menu;
mod updates;

use std::any::Any;
use std::panic::{self, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use riffle_companion::catalog::Named;
use riffle_companion::clients::{Client, System};
use riffle_companion::overlay::{DeckLine, Guess, Overlay};
use riffle_companion::permissions::Permissions;
use riffle_companion::{Companion, Folders, Opened, View, rest};
use serde_json::json;
use tauri::{
    AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, RunEvent, State, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_window_state::StateFlags;

/// How often the logs are looked at.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// The overlay's size and its distance from the screen's top right corner, in points.
const OVERLAY: (f64, f64) = (320.0, 480.0);
const MARGIN: f64 = 24.0;
const MAIN: &str = "main";
const OVERLAY_WINDOW: &str = "overlay";
/// Told to the pages when what they show may have changed.
const CHANGED: &str = "changed";
/// The file, in the program's settings folder, that keeps the main window's size and
/// place between runs.
const WINDOW_STATE: &str = "window-state.json";

struct Shown {
    companion: Mutex<Companion>,
    /// Why the last look at the logs failed, until a look succeeds.
    failure: Mutex<Option<String>>,
    /// The file that keeps the main window's size and place.
    window_state: PathBuf,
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

/// Take a lock even when a thread panicked while holding it. Whatever the panic left
/// half done is reported on its own, and every later request still gets an answer.
fn held<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Make no core dump of the program, nor of the web view processes it starts on Linux,
/// which inherit the limit: a dump would put the person's games, held in memory only, on
/// the disk. The system's own dumps and its crash catcher, `systemd-coredump` where there
/// is one, honour the limit.
#[cfg(unix)]
fn no_core_dumps() {
    use rustix::process::{Resource, Rlimit, getrlimit, setrlimit};
    let limit = getrlimit(Resource::Core);
    let none = Rlimit {
        current: Some(0),
        ..limit
    };
    if let Err(error) = setrlimit(Resource::Core, none) {
        eprintln!("riffle-companion: core dumps could not be turned off: {error}");
    }
}

/// Tell the person something in a native message box.
fn tell(app: &AppHandle, message: impl Into<String>, kind: MessageDialogKind) {
    let mut dialog = app.dialog().message(message).kind(kind);
    if let Some(window) = app.get_webview_window(MAIN) {
        dialog = dialog.parent(&window);
    }
    dialog.show(|_| {});
}

/// Bring the main window to the front, as a second launch or a menu command does.
fn front(app: &AppHandle) -> Option<WebviewWindow> {
    let window = app.get_webview_window(MAIN)?;
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
    Some(window)
}

/// The time, in milliseconds since the start of 1970 in UTC.
fn now() -> i64 {
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    since.map_or(0, |since| {
        i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
    })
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
        held(&shown.companion).overlay()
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
    if let Some(failure) = held(&shown.failure).clone() {
        return Err(failure);
    }
    let mut view = told(held(&shown.companion).view())?;
    // The window's size and place are kept by this program, not the library, so it is
    // this program that lists their file.
    view.paths.push(Opened {
        path: shown.window_state.clone(),
        what: "window",
        written: true,
    });
    Ok(view)
}

#[tauri::command]
fn overlay(shown: State<Shown>) -> Overlay {
    shown.asked(OVERLAY_WINDOW).fetch_add(1, Ordering::Relaxed);
    overlay_now(&shown)
}

#[tauri::command]
fn guess(shown: State<Shown>) -> Option<Guess> {
    held(&shown.companion).guess()
}

/// Offer a file the page made, such as the matches it shows, to save.
#[tauri::command]
fn download(app: AppHandle, name: String, text: String) {
    downloads::save_as(&app, &name, text);
}

/// Offer the logs held of a client version not yet checked, to save. The program writes
/// them itself, so the client's own lines never pass through the page.
#[tauri::command]
fn download_held_log(app: AppHandle, shown: State<Shown>, client: Client, name: String) {
    let text = held(&shown.companion).held_log(client);
    downloads::save_as(&app, &name, text);
}

#[tauri::command]
fn set_tournament_mode(app: AppHandle, shown: State<Shown>, on: bool) -> Told<()> {
    told(held(&shown.companion).set_tournament_mode(on))?;
    refresh(&app);
    Ok(())
}

#[tauri::command]
fn set_log(app: AppHandle, shown: State<Shown>, client: Client, path: Option<PathBuf>) -> Told<()> {
    told(held(&shown.companion).set_log(client, path))?;
    refresh(&app);
    Ok(())
}

/// What a panic says, when it says it in words.
fn panic_message(payload: &(dyn Any + Send)) -> &str {
    let text = payload.downcast_ref::<&str>().copied();
    let owned = payload.downcast_ref::<String>().map(String::as_str);
    text.or(owned).unwrap_or("no reason given")
}

/// Look at the logs once. Gives whether what the pages show changed, and why the look
/// failed, if it did, a panic included, so that one bad look stops neither this thread
/// nor the pages.
fn look(shown: &Shown) -> (bool, Option<String>) {
    let stepped = panic::catch_unwind(AssertUnwindSafe(|| held(&shown.companion).step(now())));
    match stepped {
        Ok(Ok(changed)) => (changed, None),
        Ok(Err(error)) => (false, Some(error.to_string())),
        Err(payload) => {
            let reason = panic_message(payload.as_ref());
            (false, Some(format!("reading the logs failed: {reason}")))
        }
    }
}

/// Look at the logs for as long as the program runs, and tell the pages when what they
/// show changed or a look failed, so that a failure reaches the window as well as the
/// standard error.
fn follow(app: &AppHandle) {
    let shown = app.state::<Shown>();
    loop {
        let began = Instant::now();
        let (changed, failure) = look(&shown);
        if let Some(failure) = &failure {
            eprintln!("riffle-companion: {failure}");
        }
        let before = std::mem::replace(&mut *held(&shown.failure), failure.clone());
        if changed || before != failure {
            refresh(app);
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

/// The companion's own window, from the settings, with its menu where the system puts a
/// menu on the window rather than on the screen. Its web view saves no download itself.
fn open_main(app: &AppHandle) -> tauri::Result<()> {
    let settings = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == MAIN);
    let settings = settings.expect("the settings describe the main window");
    let mut window = WebviewWindowBuilder::from_config(app, settings)?;
    let menu = menu::build(app)?;
    if cfg!(target_os = "macos") {
        app.set_menu(menu)?;
    } else {
        window = window.menu(menu);
    }
    window.on_download(downloads::refused).build()?;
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
    downloads::remove_staged(&app.path().app_cache_dir()?);
    // Signing in is not built, so there is no service to send to and nothing is sent.
    let companion = Companion::open(folders, System::current(), Permissions::built_in(), None)?;
    let overlays = proof || companion.may_overlay();
    app.manage(Shown {
        companion: Mutex::new(companion),
        failure: Mutex::new(None),
        window_state: app.path().app_config_dir()?.join(WINDOW_STATE),
        proof,
        asked: Default::default(),
    });
    app.manage(menu::Zoom::default());
    app.manage(updates::Updates::default());
    open_main(app)?;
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
    } else {
        updates::follow(app);
    }
    Ok(())
}

fn main() {
    #[cfg(unix)]
    no_core_dumps();
    let proof = std::env::args().any(|argument| argument == "--window-proof");
    // The size and place of the main window are kept; the overlay places itself.
    let window_state = tauri_plugin_window_state::Builder::new()
        .with_filename(WINDOW_STATE)
        .with_denylist(&[OVERLAY_WINDOW])
        .with_state_flags(
            StateFlags::SIZE
                | StateFlags::POSITION
                | StateFlags::MAXIMIZED
                | StateFlags::FULLSCREEN,
        )
        .build();
    let app = tauri::Builder::default()
        // First, so that a second copy hands over before it opens anything: two copies
        // would both follow the same logs.
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            front(app);
        }))
        .plugin(window_state)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            view,
            overlay,
            guess,
            set_tournament_mode,
            set_log,
            download,
            download_held_log
        ])
        .on_menu_event(menu::chosen)
        .setup(move |app| open(app.handle(), proof))
        .on_window_event(|window, event| {
            // The overlay is no window a person can close, so the program ends with its
            // own window.
            if window.label() == MAIN && matches!(event, WindowEvent::Destroyed) {
                window.app_handle().exit(0);
            }
        })
        .build(tauri::generate_context!())
        .expect("the companion's window opens");
    app.run(|app, event| {
        if let RunEvent::Exit = event {
            updates::install(app);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lock_poisoned_by_a_panic_is_still_taken() {
        let mutex = Mutex::new(1);
        let poisoned = panic::catch_unwind(|| {
            let _guard = mutex.lock().unwrap();
            panic!("a look at the logs went wrong");
        });
        assert!(poisoned.is_err() && mutex.is_poisoned());
        *held(&mutex) += 1;
        assert_eq!(*held(&mutex), 2);
    }

    #[cfg(unix)]
    #[test]
    fn the_program_makes_no_core_dump() {
        use rustix::process::{Resource, getrlimit};
        no_core_dumps();
        assert_eq!(getrlimit(Resource::Core).current, Some(0));
    }

    #[test]
    fn a_panic_is_told_in_its_own_words() {
        let told = |payload: Box<dyn Any + Send>| panic_message(payload.as_ref()).to_owned();
        assert_eq!(told(Box::new("out of cards")), "out of cards");
        assert_eq!(told(Box::new(String::from("a bad line"))), "a bad line");
        assert_eq!(told(Box::new(7)), "no reason given");
    }
}
