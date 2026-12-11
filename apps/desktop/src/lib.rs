//! The Tauri shell. Commands here stay thin and call into `crates/`.

mod agents;
mod appearance;
mod commands;
mod indexer;
mod keys;
#[cfg(target_os = "macos")]
mod menu;
mod plugins;
mod recent;
mod settings;
mod workspace;

use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use agents::Agents;
use nomoji_turn::Trash;
use plugins::{Plugins, Tools};
use recent::Recent;
use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::http::{HeaderValue, Response, StatusCode};
use tauri::{App, AppHandle, Context, Manager, RunEvent, Runtime, Url};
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

/// Agents, or what they are doing, may have changed.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct AgentsChanged {}

/// The user chose something in the menu bar that the UI does, by the id of its command.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct MenuChosen {
    pub id: String,
}

/// An agent has called a plugin's tool, and waits for `finish_plugin_call`.
#[derive(Debug, Clone, Serialize, Deserialize, Type, Event)]
pub struct PluginCalled {
    pub call: u32,
    /// The agent's id.
    pub agent: String,
    pub tool: String,
    /// JSON.
    pub arguments: String,
}

/// New vaults with more files and folders than this need the user's confirmation.
const LARGE_FOLDER: usize = 10_000;

/// As in `tauri.conf.json`.
const IDENTIFIER: &str = "dev.nomoji.desktop";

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
            commands::graph,
            commands::agent_touches,
            commands::resolve_link,
            appearance::settings,
            appearance::save_settings,
            appearance::snippets,
            appearance::layout,
            appearance::save_layout,
            appearance::embed,
            commands::turns,
            commands::turn_details,
            commands::unreviewed_turns,
            commands::accept_turn,
            commands::reply_to_turn,
            commands::plan_revert,
            commands::revert_turn,
            commands::highlights,
            commands::agents,
            commands::save_agent,
            commands::remove_agent,
            commands::connect_agent,
            commands::disconnect_agent,
            commands::save_key,
            commands::remove_key,
            commands::run_agent,
            commands::stop_agent,
            commands::agent_runs,
            commands::approvals,
            commands::approve,
            commands::deny,
            plugins::plugins,
            plugins::allow_plugin,
            plugins::plugin_data,
            plugins::save_plugin_data,
            plugins::read_note,
            plugins::begin_plugin_turn,
            plugins::write_as_plugin,
            plugins::end_plugin_turn,
            plugins::set_plugin_tools,
            plugins::finish_plugin_call,
            plugins::call_tool_as_agent,
        ])
        .events(collect_events![
            VaultChanged,
            SyncFailed,
            OpenProgress,
            IndexChanged,
            HistoryChanged,
            AgentsChanged,
            MenuChosen,
            PluginCalled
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
    /// Whether to keep keys in the keychain.
    pub keychain: bool,
    /// Where plugins' files are served. `None` is under `plugin:`.
    pub plugin_origin: Option<String>,
}

/// A file of a plugin that the user has allowed.
pub fn plugin_file<R: Runtime>(app: &AppHandle<R>, path: &str) -> Option<Vec<u8>> {
    app.state::<Plugins>().file(path)
}

fn serve_plugin<R: Runtime>(app: &AppHandle<R>, path: &str) -> Response<Vec<u8>> {
    let (status, body) = match plugin_file(app, path) {
        Some(bytes) => (200, bytes),
        None => (404, Vec::new()),
    };
    let mut response = Response::new(body);
    *response.status_mut() = StatusCode::from_u16(status).unwrap_or_default();
    let headers = response.headers_mut();
    headers.insert("Content-Type", HeaderValue::from_static(plugins::media(path)));
    // Modules from another address need this. Only the app's own window can ask.
    headers.insert("Access-Control-Allow-Origin", HeaderValue::from_static("*"));
    response
}

/// Whether the window may show an address: only the app. A link, or a plugin, could lead elsewhere,
/// and take what is in notes along.
fn may_show(url: &Url) -> bool {
    match url.scheme() {
        "tauri" => true,
        "http" | "https" if url.host_str() == Some("tauri.localhost") => true,
        "http" => {
            tauri::is_dev() && url.host_str() == Some("localhost") && url.port() == Some(1420)
        }
        _ => false,
    }
}

/// Builds the app on any Tauri runtime, so that tests can use one without a window.
pub fn build<R: Runtime>(
    app: tauri::Builder<R>,
    context: Context<R>,
    system: System<R>,
) -> tauri::Result<App<R>> {
    let ipc = ipc();
    let navigation = tauri::plugin::Builder::<R>::new("navigation")
        .on_navigation(|_, url| may_show(url))
        .build();
    let app = app
        .invoke_handler(ipc.invoke_handler())
        .register_uri_scheme_protocol("plugin", |context, request| {
            serve_plugin(context.app_handle(), request.uri().path())
        })
        .plugin(navigation)
        .build(context)?;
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
    let folder = (system.config_folder)(app.handle());
    app.manage(Recent::new(folder.clone()));
    let handle = app.handle().clone();
    let on_change = move || drop(AgentsChanged {}.emit(&handle));
    let handle = app.handle().clone();
    let tools = Arc::new(Tools::new(move |called: PluginCalled| drop(called.emit(&handle))));
    app.manage(tools.clone());
    // Windows has no other way to write it.
    let usual = if cfg!(windows) { "http://plugin.localhost" } else { "plugin://localhost" };
    let origin = system.plugin_origin.unwrap_or_else(|| usual.to_owned());
    app.manage(Plugins::new(folder.clone(), origin));
    app.manage(Agents::new(folder, system.keychain, tools, on_change));
    Ok(app)
}

/// Lets a program use the vault that is open in the app, over standard input and output.
pub fn mcp(args: &[String]) -> Result<(), String> {
    // The same as `app_config_dir`.
    let config = dirs::config_dir().ok_or("There is nowhere to keep settings")?;
    agents::relay(args, &config.join(IDENTIFIER), io::stdin().lock(), io::stdout().lock())
}

/// What `tauri.conf.json` says, and the app's page.
pub fn context<R: Runtime>() -> Context<R> {
    tauri::generate_context!()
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
        keychain: true,
        plugin_origin: None,
    };
    let app = build(app, context(), system)?;
    app.run(|app, event| {
        if matches!(event, RunEvent::Exit) {
            app.state::<Workspace>().close();
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_shows_only_the_app() {
        for url in ["tauri://localhost/", "http://tauri.localhost/", "https://tauri.localhost/a"] {
            assert!(may_show(&url.parse().unwrap()), "{url}");
        }
        for url in ["https://example.com/?notes", "plugin://localhost/a", "file:///a", "data:a,b"] {
            assert!(!may_show(&url.parse().unwrap()), "{url}");
        }
    }
}
