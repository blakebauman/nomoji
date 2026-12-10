//! The Tauri shell. Commands here stay thin and call into `crates/`.

mod commands;
mod indexer;
#[cfg(target_os = "macos")]
mod menu;
mod recent;
mod workspace;

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use nomoji_turn::Trash;
use recent::Recent;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{App, AppHandle, Context, Manager, RunEvent, Runtime};
use tauri_plugin_dialog::DialogExt;
use tauri_specta::{Builder, ErrorHandlingMode, Event, collect_commands, collect_events};
use workspace::{Events, Workspace};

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

/// How far opening a vault has got.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct OpenProgress {
    /// Files checked, or files and folders found while there is no total.
    pub done: u32,
    pub total: Option<u32>,
}

/// Searches, backlinks and tags may have changed.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct IndexChanged {}

/// Turns have begun, ended or been reviewed.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct HistoryChanged {}

/// New vaults with more files and folders than this need the user's confirmation.
const LARGE_FOLDER: usize = 10_000;

const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// Every command and event the UI can use. Also used to generate `web/ipc`.
pub fn ipc<R: Runtime>() -> Builder<R> {
    Builder::new()
        .error_handling(ErrorHandlingMode::Result)
        .commands(collect_commands![
            commands::app_info,
            commands::pick_folder,
            commands::current_vault,
            commands::recent_vaults,
            commands::close_vault,
            commands::open_vault,
            commands::cancel_open,
            commands::list_entries,
            commands::open_note,
            commands::save_note,
            commands::close_note,
            commands::save_draft,
            commands::remove_draft,
            commands::drafts,
            commands::create_note,
            commands::create_folder,
            commands::move_entry,
            commands::trash_entry,
            commands::links_to_update,
            commands::search,
            commands::tags,
            commands::backlinks,
            commands::resolve_link,
            commands::turns,
            commands::turn_details,
            commands::unreviewed_turns,
            commands::accept_turn,
            commands::reply_to_turn,
            commands::plan_revert,
            commands::revert_turn,
            commands::highlights,
        ])
        .events(collect_events![
            VaultChanged,
            SyncFailed,
            OpenProgress,
            IndexChanged,
            HistoryChanged
        ])
}

/// What the app needs from the system, so that tests can replace it.
pub struct System<R: Runtime> {
    pub trash: Trash,
    /// Asks the user for a folder.
    pub pick_folder: fn(&AppHandle<R>) -> Option<PathBuf>,
    /// How many files and folders make a folder large.
    pub large_folder: usize,
    /// Where to keep settings.
    pub config_folder: fn(&AppHandle<R>) -> Option<PathBuf>,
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
    let handle = app.handle();
    let [picker, changed, failed, progress, indexed, history] = [(); 6].map(|()| handle.clone());
    let reported = Mutex::new(Instant::now());
    // A window that is closing cannot be told of events, and does not need to be.
    let events = Events {
        changed: Box::new(move |event| drop(event.emit(&changed))),
        failed: Box::new(move |event| drop(event.emit(&failed))),
        indexed: Box::new(move || drop(IndexChanged {}.emit(&indexed))),
        history: Box::new(move || drop(HistoryChanged {}.emit(&history))),
        progress: Box::new(move |event| {
            let mut reported = reported.lock().unwrap_or_else(PoisonError::into_inner);
            if reported.elapsed() >= PROGRESS_INTERVAL {
                *reported = Instant::now();
                drop(event.emit(&progress));
            }
        }),
    };
    app.manage(Workspace::new(
        system.trash,
        system.large_folder,
        move || (system.pick_folder)(&picker),
        events,
    ));
    app.manage(Recent::new((system.config_folder)(app.handle())));
    Ok(app)
}

pub fn run() -> tauri::Result<()> {
    let app = tauri::Builder::default().plugin(tauri_plugin_dialog::init());
    #[cfg(target_os = "macos")]
    let app = app.menu(menu::menu).on_menu_event(menu::on_event);
    let system = System {
        trash: nomoji_vault::move_to_trash,
        pick_folder: |app| app.dialog().file().blocking_pick_folder()?.into_path().ok(),
        large_folder: LARGE_FOLDER,
        config_folder: |app| app.path().app_config_dir().ok(),
    };
    let app = build(app, tauri::generate_context!(), system)?;
    app.run(|app, event| {
        if matches!(event, RunEvent::Exit) {
            app.state::<Workspace>().close();
        }
    });
    Ok(())
}
