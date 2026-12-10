//! The Tauri shell. Commands here stay thin and call into `crates/`.

use nomoji_bindings::AppInfo;
use tauri_specta::{Builder, collect_commands};

#[tauri::command]
#[specta::specta]
fn app_info() -> AppInfo {
    AppInfo::current()
}

/// Every command the UI can call. Also used to generate `packages/ipc`.
pub fn ipc() -> Builder<tauri::Wry> {
    Builder::new().commands(collect_commands![app_info])
}

pub fn run() -> tauri::Result<()> {
    tauri::Builder::default().invoke_handler(ipc().invoke_handler()).run(tauri::generate_context!())
}
