use tauri::menu::{AboutMetadata, Menu, PredefinedMenuItem as Item, Submenu};
use tauri::{AppHandle, Runtime};

/// Tauri's default menu without Close Window, whose shortcut closes a tab here.
pub fn menu<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<Menu<R>> {
    let name = &app.package_info().name;
    let application = Submenu::with_items(
        app,
        name,
        true,
        &[
            &Item::about(app, None, Some(AboutMetadata::default()))?,
            &Item::separator(app)?,
            &Item::services(app, None)?,
            &Item::separator(app)?,
            &Item::hide(app, None)?,
            &Item::hide_others(app, None)?,
            &Item::show_all(app, None)?,
            &Item::separator(app)?,
            &Item::quit(app, None)?,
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
    let window = Submenu::with_items(
        app,
        "Window",
        true,
        &[&Item::minimize(app, None)?, &Item::maximize(app, None)?, &Item::fullscreen(app, None)?],
    )?;
    Menu::with_items(app, &[&application, &edit, &window])
}
