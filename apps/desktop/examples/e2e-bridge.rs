//! Runs the real commands without a window, for Playwright: see `web/app/e2e/app.ts`.
//!
//! Reads `{"id", "cmd", "args"}` from standard input, one per line. Writes `{"id", "ok"}` or
//! `{"id", "error"}` for each, and `{"event", "payload"}` as events happen.

use std::error::Error;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::Path;

use nomoji_desktop::System;
use serde::Deserialize;
use serde_json::{Value, json};
use tauri::ipc::{CallbackFn, InvokeBody, InvokeResponseBody};
use tauri::test::{INVOKE_KEY, get_ipc_response, mock_builder, mock_context, noop_assets};
use tauri::webview::InvokeRequest;
use tauri::{Listener, WebviewWindowBuilder};

#[derive(Deserialize)]
struct Request {
    id: u64,
    cmd: String,
    args: Value,
}

fn main() -> Result<(), Box<dyn Error>> {
    let system = System {
        trash: delete,
        pick_folder: |_| std::env::var_os("NOMOJI_E2E_VAULT").map(Into::into),
        large_folder: 20,
        config_folder: |_| std::env::var_os("NOMOJI_E2E_CONFIG").map(Into::into),
        keychain: false,
        plugin_origin: Some("http://localhost:1420/plugin".to_owned()),
    };
    let app = nomoji_desktop::build(mock_builder(), mock_context(noop_assets()), system)?;
    let webview = WebviewWindowBuilder::new(&app, "main", Default::default()).build()?;
    for name in [
        "vault-changed",
        "sync-failed",
        "open-progress",
        "index-changed",
        "history-changed",
        "agents-changed",
        "plugin-called",
    ] {
        app.listen_any(name, move |event| {
            let payload = serde_json::from_str(event.payload()).unwrap_or(Value::Null);
            send(&json!({ "event": name, "payload": payload }));
        });
    }
    // On Windows, Tauri serves the app from a different origin.
    let url = if cfg!(windows) { "http://tauri.localhost" } else { "tauri://localhost" };
    for line in io::stdin().lock().lines() {
        let Request { id, cmd, args } = serde_json::from_str(&line?)?;
        // As a request to `plugin:` would.
        if cmd == "plugin-file" {
            let path = args["path"].as_str().unwrap_or_default();
            let text = nomoji_desktop::plugin_file(app.handle(), path)
                .map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
            send(&json!({ "id": id, "ok": text }));
            continue;
        }
        let request = InvokeRequest {
            cmd,
            callback: CallbackFn(0),
            error: CallbackFn(1),
            url: url.parse()?,
            body: InvokeBody::Json(args),
            headers: Default::default(),
            invoke_key: INVOKE_KEY.to_owned(),
        };
        send(&match get_ipc_response(&webview, request) {
            Ok(InvokeResponseBody::Json(ok)) => {
                json!({ "id": id, "ok": serde_json::from_str::<Value>(&ok)? })
            }
            Ok(InvokeResponseBody::Raw(_)) => json!({ "id": id, "error": "unexpected bytes" }),
            Err(error) => json!({ "id": id, "error": error }),
        });
    }
    Ok(())
}

/// Tests must not fill the trash of whoever runs them.
fn delete(path: &Path) -> io::Result<()> {
    if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }
}

fn send(message: &Value) {
    // Playwright has gone away, and closing standard input will end this process too.
    let _ = writeln!(io::stdout().lock(), "{message}");
}
