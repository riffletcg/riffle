//! The program's menu, laid out as each system lays out its own programs' menus.
//!
//! On a Mac the menu is the screen's, with the program's own menu first (About, Settings,
//! Hide, and Quit) and an Edit menu, without which copying from the page does not work.
//! On Windows and Linux it is the main window's, with About in the Help menu.
//!
//! Text size: WebView2 and WebKitGTK already follow the system's text size, so the zoom
//! here is the person's own on top of it. A Mac has no system text size for programs, so
//! there the zoom is the only one.

use std::sync::Mutex;

use tauri::menu::{
    AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem, Submenu, SubmenuBuilder,
};
use tauri::{AppHandle, Manager, Wry};

use crate::{front, held, updates};

const NAME: &str = "Riffle Companion";
const SETTINGS: &str = "settings";
const ZOOM_IN: &str = "zoom-in";
const ZOOM_OUT: &str = "zoom-out";
const ACTUAL_SIZE: &str = "actual-size";
const CHECK_FOR_UPDATES: &str = "check-for-updates";
const QUIT: &str = "quit";

/// The zoom levels a browser offers, smallest to largest.
const LEVELS: [f64; 13] = [
    0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0,
];
const ACTUAL: usize = 5;

/// The main window's zoom, as a place in [`LEVELS`].
pub struct Zoom(Mutex<usize>);

impl Default for Zoom {
    fn default() -> Self {
        Self(Mutex::new(ACTUAL))
    }
}

/// The zoom level a step away from `level`, held to the levels there are.
fn step(level: usize, by: isize) -> usize {
    level.saturating_add_signed(by).min(LEVELS.len() - 1)
}

fn item(app: &AppHandle, id: &str, text: &str, keys: Option<&str>) -> tauri::Result<MenuItem<Wry>> {
    MenuItem::with_id(app, id, text, true, keys)
}

/// The About window: the version, the licence, and where the source is.
fn about(app: &AppHandle) -> tauri::Result<PredefinedMenuItem<Wry>> {
    let source = env!("CARGO_PKG_REPOSITORY");
    let licence = format!("Licence: {}", env!("CARGO_PKG_LICENSE"));
    let metadata = AboutMetadata {
        name: Some(NAME.into()),
        version: Some(app.package_info().version.to_string()),
        comments: app.config().bundle.short_description.clone(),
        license: Some(licence.clone()),
        website: Some(source.into()),
        website_label: Some("Source code".into()),
        // A Mac's About window shows neither a licence nor a website, only credits.
        credits: Some(format!("{licence}\nSource code: {source}")),
        icon: app.default_window_icon().cloned(),
        ..AboutMetadata::default()
    };
    PredefinedMenuItem::about(app, Some(&format!("About {NAME}")), Some(metadata))
}

/// The View menu: the zoom, and on a Mac, full screen.
fn view(app: &AppHandle, mac: bool) -> tauri::Result<Submenu<Wry>> {
    let actual = if mac { "Actual Size" } else { "Reset Zoom" };
    let zoom = [
        item(app, ACTUAL_SIZE, actual, Some("CmdOrCtrl+0"))?,
        item(app, ZOOM_IN, "Zoom In", Some("CmdOrCtrl+="))?,
        item(app, ZOOM_OUT, "Zoom Out", Some("CmdOrCtrl+-"))?,
    ];
    let menu = SubmenuBuilder::new(app, if mac { "View" } else { "&View" });
    if mac {
        menu.items(&[&zoom[0], &zoom[1], &zoom[2]])
            .separator()
            .fullscreen()
            .build()
    } else {
        menu.items(&[&zoom[1], &zoom[2], &zoom[0]]).build()
    }
}

/// The menu as a Mac shows it, across the top of the screen.
fn mac(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    let own = SubmenuBuilder::new(app, NAME)
        .item(&about(app)?)
        .item(&item(app, CHECK_FOR_UPDATES, "Check for Updates…", None)?)
        .separator()
        .item(&item(app, SETTINGS, "Settings…", Some("Cmd+,"))?)
        .separator()
        .services()
        .separator()
        .hide()
        .hide_others()
        .show_all()
        .separator()
        .quit()
        .build()?;
    let edit = SubmenuBuilder::new(app, "Edit")
        .undo()
        .redo()
        .separator()
        .cut()
        .copy()
        .paste()
        .select_all()
        .build()?;
    let window = SubmenuBuilder::new(app, "Window")
        .minimize()
        .maximize()
        .separator()
        .bring_all_to_front()
        .build()?;
    #[cfg(target_os = "macos")]
    window.set_as_windows_menu_for_nsapp()?;
    Menu::with_items(app, &[&own, &edit, &view(app, true)?, &window])
}

/// The menu as Windows and Linux show it, in the main window. Windows calls ending the
/// program Exit, with no key of its own beside closing the window; Linux calls it Quit,
/// on Ctrl+Q. Linux leaves editing to the page's own keys, since its Edit items need a
/// library that sends keystrokes.
fn window(app: &AppHandle, windows: bool) -> tauri::Result<Menu<Wry>> {
    let (settings, quit, keys) = if windows {
        ("&Settings", "E&xit", None)
    } else {
        ("&Preferences", "&Quit", Some("Ctrl+Q"))
    };
    let file = SubmenuBuilder::new(app, "&File")
        .item(&item(app, SETTINGS, settings, Some("Ctrl+,"))?)
        .separator()
        .item(&item(app, QUIT, quit, keys)?)
        .build()?;
    let help = SubmenuBuilder::new(app, "&Help")
        .item(&item(app, CHECK_FOR_UPDATES, "Check for &Updates…", None)?)
        .separator()
        .item(&about(app)?)
        .build()?;
    let view = view(app, false)?;
    if windows {
        let edit = SubmenuBuilder::new(app, "&Edit")
            .undo()
            .redo()
            .separator()
            .cut()
            .copy()
            .paste()
            .separator()
            .select_all()
            .build()?;
        Menu::with_items(app, &[&file, &edit, &view, &help])
    } else {
        Menu::with_items(app, &[&file, &view, &help])
    }
}

/// The program's menu for the system it runs on.
pub fn build(app: &AppHandle) -> tauri::Result<Menu<Wry>> {
    if cfg!(target_os = "macos") {
        mac(app)
    } else {
        window(app, cfg!(windows))
    }
}

/// Set the main window's zoom a step in or out, or back to the actual size.
fn zoom(app: &AppHandle, by: Option<isize>) {
    let zoom = app.state::<Zoom>();
    let mut level = held(&zoom.0);
    *level = by.map_or(ACTUAL, |by| step(*level, by));
    if let Some(window) = app.get_webview_window(crate::MAIN) {
        let _ = window.set_zoom(LEVELS[*level]);
    }
}

/// Do what the person chose from the menu.
pub fn chosen(app: &AppHandle, event: MenuEvent) {
    match event.id().as_ref() {
        SETTINGS => {
            // The page's own link to its settings, so that the menu and the page go to
            // the same place in the same way.
            if let Some(window) = front(app) {
                let _ = window.eval("document.querySelector('a[href=\"#privacy\"]')?.click()");
            }
        }
        ZOOM_IN => zoom(app, Some(1)),
        ZOOM_OUT => zoom(app, Some(-1)),
        ACTUAL_SIZE => zoom(app, None),
        CHECK_FOR_UPDATES => updates::check_now(app),
        QUIT => app.exit(0),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_zoom_steps_through_the_levels_and_stops_at_either_end() {
        assert_eq!(LEVELS[ACTUAL], 1.0);
        assert_eq!(LEVELS[step(ACTUAL, 1)], 1.1);
        assert_eq!(LEVELS[step(ACTUAL, -1)], 0.9);
        assert_eq!(step(0, -1), 0);
        assert_eq!(step(LEVELS.len() - 1, 1), LEVELS.len() - 1);
    }
}
