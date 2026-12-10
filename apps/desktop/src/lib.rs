//! The Tauri shell. Commands here stay thin and call into `crates/`.

mod commands;
mod workspace;

use nomoji_turn::Trash;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{App, Context, Manager, RunEvent, Runtime};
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

/// Builds the app on any Tauri runtime, so that tests can use one without a window.
pub fn build<R: Runtime>(
    app: tauri::Builder<R>,
    context: Context<R>,
    trash: Trash,
) -> tauri::Result<App<R>> {
    let ipc = ipc();
    let app = app.invoke_handler(ipc.invoke_handler()).build(context)?;
    ipc.mount_events(&app);
    let (changed, failed) = (app.handle().clone(), app.handle().clone());
    app.manage(Workspace::new(
        trash,
        // A window that is closing cannot be told, and does not need to be.
        move |event| drop(event.emit(&changed)),
        move |event| drop(event.emit(&failed)),
    ));
    Ok(app)
}

pub fn run() -> tauri::Result<()> {
    let app = tauri::Builder::default();
    let app = build(app, tauri::generate_context!(), nomoji_vault::move_to_trash)?;
    app.run(|app, event| {
        if matches!(event, RunEvent::Exit) {
            app.state::<Workspace>().close();
        }
    });
    Ok(())
}
