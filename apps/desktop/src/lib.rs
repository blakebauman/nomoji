//! The Tauri shell. Commands here stay thin and call into `crates/`.

mod commands;
#[cfg(target_os = "macos")]
mod menu;
mod workspace;

use std::path::PathBuf;

use nomoji_turn::Trash;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{App, AppHandle, Context, Manager, RunEvent, Runtime};
use tauri_plugin_dialog::DialogExt;
use tauri_specta::{Builder, ErrorHandlingMode, Event, collect_commands, collect_events};
use workspace::Workspace;

/// Other programs changed these paths.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct VaultChanged {
    pub paths: Vec<String>,
}

/// Checking for changes by other programs failed.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct SyncFailed {
    pub message: String,
}

/// Every command and event the UI can use. Also used to generate `web/ipc`.
pub fn ipc<R: Runtime>() -> Builder<R> {
    Builder::new()
        .error_handling(ErrorHandlingMode::Result)
        .commands(collect_commands![
            commands::app_info,
            commands::pick_vault,
            commands::current_vault,
            commands::open_vault,
            commands::list_entries,
            commands::open_note,
            commands::save_note,
            commands::close_note,
            commands::create_note,
            commands::create_folder,
            commands::move_entry,
            commands::trash_entry,
        ])
        .events(collect_events![VaultChanged, SyncFailed])
}

/// What the app needs from the system, so that tests can replace it.
pub struct System<R: Runtime> {
    pub trash: Trash,
    /// Asks the user for a folder.
    pub pick_folder: fn(&AppHandle<R>) -> Option<PathBuf>,
}

/// Builds the app on any Tauri runtime, so that tests can use one without a window.
pub fn build<R: Runtime>(
    app: tauri::Builder<R>,
    context: Context<R>,
    system: System<R>,
) -> tauri::Result<App<R>> {
    let ipc = ipc();
    let app = app.invoke_handler(ipc.invoke_handler()).build(context)?;
    ipc.mount_events(&app);
    let (picker, changed, failed) =
        (app.handle().clone(), app.handle().clone(), app.handle().clone());
    app.manage(Workspace::new(
        system.trash,
        move || (system.pick_folder)(&picker),
        // A window that is closing cannot be told, and does not need to be.
        move |event| drop(event.emit(&changed)),
        move |event| drop(event.emit(&failed)),
    ));
    Ok(app)
}

pub fn run() -> tauri::Result<()> {
    let app = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    #[cfg(target_os = "macos")]
    let app = app.menu(menu::menu).on_menu_event(menu::on_event);
    let system = System {
        trash: nomoji_vault::move_to_trash,
        pick_folder: |app| app.dialog().file().blocking_pick_folder()?.into_path().ok(),
    };
    let app = build(app, tauri::generate_context!(), system)?;
    app.run(|app, event| {
        if matches!(event, RunEvent::Exit) {
            app.state::<Workspace>().close();
        }
    });
    Ok(())
}
