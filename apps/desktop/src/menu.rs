use tauri::menu::{AboutMetadata, Menu, MenuEvent, MenuItem, PredefinedMenuItem as Item, Submenu};
use tauri::{AppHandle, Manager, Runtime};
use tauri_specta::Event;

use crate::MenuChosen;

const QUIT: &str = "quit";

/// Tauri's default menu, except that Close Window is gone, since its shortcut closes a tab here,
/// and Quit closes the window, so that the UI can save first. It has the UI's own commands for tabs
/// too, under the ids that those have there.
pub fn menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let name = &app.package_info().name;
    // Otherwise macOS uses the program's name.
    let about = AboutMetadata { name: Some(name.clone()), ..AboutMetadata::default() };
    let application = Submenu::with_items(
        app,
        name,
        true,
        &[
            &Item::about(app, Some(&format!("About {name}")), Some(about))?,
            &Item::separator(app)?,
            &Item::services(app, None)?,
            &Item::separator(app)?,
            &Item::hide(app, Some(&format!("Hide {name}")))?,
            &Item::hide_others(app, None)?,
            &Item::show_all(app, None)?,
            &Item::separator(app)?,
            &MenuItem::with_id(app, QUIT, format!("Quit {name}"), true, Some("CmdOrCtrl+Q"))?,
        ],
    )?;
    // Copy and paste do not work on macOS without these.
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &Item::undo(app, None)?,
            &Item::redo(app, None)?,
            &Item::separator(app)?,
            &Item::cut(app, None)?,
            &Item::copy(app, None)?,
            &Item::paste(app, None)?,
            &Item::select_all(app, None)?,
        ],
    )?;
    let item =
        |id: &str, name: &str, keys: &str| MenuItem::with_id(app, id, name, true, Some(keys));
    let file = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &item("note.new", "New Note", "CmdOrCtrl+N")?,
            &item("note.go", "Go to Note…", "CmdOrCtrl+P")?,
            &Item::separator(app)?,
            &item("tab.close", "Close Tab", "CmdOrCtrl+W")?,
            &item("tab.reopen", "Reopen Closed Tab", "CmdOrCtrl+Shift+T")?,
        ],
    )?;
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &Item::minimize(app, None)?,
            &Item::maximize(app, None)?,
            &Item::fullscreen(app, None)?,
            &Item::separator(app)?,
            &item("tab.next", "Next Tab", "Ctrl+Tab")?,
            &item("tab.previous", "Previous Tab", "Ctrl+Shift+Tab")?,
        ],
    )?;
    Menu::with_items(app, &[&application, &file, &edit, &window])
}

pub fn on_event<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    if event.id() == QUIT {
        for window in app.webview_windows().values() {
            // A window that is already closing needs no help.
            let _ = window.close();
        }
    } else {
        // A window that is closing has nothing to do.
        let _ = MenuChosen { id: event.id().0.clone() }.emit(app);
    }
}
