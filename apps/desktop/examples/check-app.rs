//! Starts the real app, in the system's own web view, with a plugin that tries what tests in a
//! browser can't. Run with `pnpm check:app`.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use std::{fs, thread};

use nomoji_desktop::System;
use nomoji_vault::ContentHash;
use serde_json::{Value, json};

/// How long the app may take.
const PATIENCE: Duration = Duration::from_secs(90);

const PLUGIN: [(&str, &str); 3] = [
    ("main.js", include_str!("../../../web/app/e2e/check-app.js")),
    ("manifest.json", r#"{ "id": "check", "name": "Check", "version": "1", "apiVersion": 1 }"#),
    ("other.js", "export const imported = true;"),
];

/// Where the app keeps settings, so that it leaves the user's alone.
static CONFIG: OnceLock<PathBuf> = OnceLock::new();

fn main() -> Result<(), Box<dyn Error>> {
    if tauri::is_dev() {
        return Err("This needs the app's own page: use `pnpm check:app`.".into());
    }
    let dir = tempfile::tempdir()?;
    let vault = dir.path().join("vault");
    prepare(&vault, CONFIG.get_or_init(|| dir.path().join("config")))?;
    let mut context = nomoji_desktop::context();
    // The web view keeps things under this name.
    context.config_mut().identifier = "dev.nomoji.check".to_owned();
    let system = System {
        trash: |_| Ok(()),
        pick_folder: |_| None,
        large_folder: usize::MAX,
        config_folder: |_| CONFIG.get().cloned(),
        keychain: false,
        plugin_origin: None,
    };
    let app = nomoji_desktop::build(tauri::Builder::<tauri::Wry>::default(), context, system)?;
    let handle = app.handle().clone();
    thread::spawn(move || {
        let problems = match wait_for(&vault.join("Result.md")) {
            Some(result) => {
                println!("{result:#}");
                problems(&result)
            }
            None => vec!["The plugin didn't finish.".to_owned()],
        };
        drop(dir);
        for problem in &problems {
            eprintln!("{problem}");
        }
        // Ending the process from here could crash the system's own threads.
        handle.exit(i32::from(!problems.is_empty()));
    });
    app.run(|_, _| {});
    Ok(())
}

/// Makes a vault for the app to open, with the plugin switched on.
fn prepare(vault: &Path, config: &Path) -> Result<(), Box<dyn Error>> {
    let plugin = vault.join(".nomoji/plugins/check");
    fs::create_dir_all(&plugin)?;
    fs::create_dir_all(config)?;
    let notes = [
        ("a.md", "[[b]] [[c]]"),
        ("b.md", "[[c]]"),
        ("c.md", ""),
        ("diagram.md", "Top\n\n```mermaid\nflowchart LR\n  a[First] --> b[Second]\n```\n"),
    ];
    for (name, text) in notes {
        fs::write(vault.join(name), text)?;
    }
    // As the app does it.
    let mut all = Vec::new();
    for (name, text) in PLUGIN {
        fs::write(plugin.join(name), text)?;
        for part in [name, text] {
            all.extend((part.len() as u64).to_le_bytes());
            all.extend(part.as_bytes());
        }
    }
    let hash = ContentHash::of(&all).to_string();
    let root = vault.canonicalize()?.to_string_lossy().into_owned();
    fs::write(config.join("recent-vaults.json"), json!([root]).to_string())?;
    fs::write(config.join("plugins.json"), json!({ root: { "check": hash } }).to_string())?;
    Ok(())
}

fn wait_for(file: &Path) -> Option<Value> {
    let start = Instant::now();
    while start.elapsed() < PATIENCE {
        let text = fs::read(file).unwrap_or_default();
        if let Ok(result) = serde_json::from_slice(&text) {
            return Some(result);
        }
        thread::sleep(Duration::from_millis(100));
    }
    None
}

fn problems(result: &Value) -> Vec<String> {
    let expected = [
        ("imported", "A plugin can't import its own files."),
        ("fetchBlocked", "A plugin could reach the network."),
        ("popupBlocked", "A plugin could open a window."),
        ("stayed", "A plugin could leave the app."),
        ("diagram", "A diagram isn't drawn."),
        ("drawn", "The graph isn't drawn."),
        ("arranged", "The graph isn't arranged."),
    ];
    let failed = expected.iter().filter(|(name, _)| result[name] != Value::Bool(true));
    failed.map(|(_, problem)| (*problem).to_owned()).collect()
}
