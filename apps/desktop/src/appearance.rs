//! What notes look like: settings, the layout, CSS snippets and embeds.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use nomoji_bindings::{EmbedInfo, IpcError, LayoutInfo, Settings, SnippetInfo};
use nomoji_markdown::{LinkKind, section};
use nomoji_vault::VaultPath;
use tauri::State;

use crate::commands::plain;
use crate::workspace::Workspace;

/// Larger images are not shown.
const MAX_IMAGE_BYTES: u64 = 20 * 1024 * 1024;

#[tauri::command(async)]
#[specta::specta]
pub fn settings(workspace: State<'_, Workspace>) -> Result<Settings, IpcError> {
    let Some(json) = workspace.with(|session| session.settings())? else {
        return Ok(Settings::default());
    };
    let settings: Settings = serde_json::from_slice(&json)
        .map_err(|error| IpcError::other(&format!("settings.json can't be read: {error}")))?;
    Ok(settings.limited())
}

#[tauri::command(async)]
#[specta::specta]
pub fn save_settings(workspace: State<'_, Workspace>, settings: Settings) -> Result<(), IpcError> {
    let json = serde_json::to_vec_pretty(&settings.limited()).map_err(|e| IpcError::other(&e))?;
    workspace.with(|session| session.save_settings(&json))
}

#[tauri::command(async)]
#[specta::specta]
pub fn snippets(workspace: State<'_, Workspace>) -> Result<Vec<SnippetInfo>, IpcError> {
    let found = workspace.with(|session| session.snippets())?;
    Ok(found.into_iter().map(|(name, css)| SnippetInfo { name, css }).collect())
}

/// How the window was arranged, if that is known.
#[tauri::command(async)]
#[specta::specta]
pub fn layout(workspace: State<'_, Workspace>) -> Result<Option<LayoutInfo>, IpcError> {
    let json = workspace.with(|session| session.layout())?;
    // A damaged one is no loss.
    Ok(json.and_then(|json| serde_json::from_slice(&json).ok()))
}

/// Does nothing if `vault` is no longer the one that is open.
#[tauri::command(async)]
#[specta::specta]
pub fn save_layout(
    workspace: State<'_, Workspace>,
    vault: String,
    layout: LayoutInfo,
) -> Result<(), IpcError> {
    let json = serde_json::to_vec_pretty(&layout).map_err(|error| IpcError::other(&error))?;
    workspace.with(|session| {
        if plain(&session.vault().root().to_string_lossy()) == vault {
            session.save_layout(&json)?;
        }
        Ok::<_, nomoji_turn::SessionError>(())
    })
}

/// What to show for an embed in the note `from`. `null` if there is nothing there.
#[tauri::command(async)]
#[specta::specta]
pub fn embed(
    workspace: State<'_, Workspace>,
    from: String,
    target: String,
    wiki: bool,
) -> Result<Option<EmbedInfo>, IpcError> {
    let from = VaultPath::new(&from)?;
    let kind = if wiki { LinkKind::Wiki } else { LinkKind::Markdown };
    let found = workspace.index(|index| Ok(index.destination(kind, &target, &from)))?;
    let Some(path) = found.map(|found| found.path) else { return Ok(None) };
    let vault = workspace.with(|session| Ok::<_, IpcError>(session.vault().clone()))?;
    let Some(entry) = vault.find(&path) else { return Ok(None) };
    let file = || Some(EmbedInfo::File { path: path.to_string() });
    // Reading it would download it.
    if entry.online_only {
        return Ok(file());
    }
    if path.is_note() {
        let Ok(source) = String::from_utf8(vault.read(&path)?) else { return Ok(file()) };
        let anchor = target.split_once('#').map(|(_, anchor)| anchor.trim());
        let text = section(&source, anchor);
        return Ok(
            text.map(|text| EmbedInfo::Note { path: path.to_string(), text: text.to_owned() })
        );
    }
    match media(path.name()) {
        Some(media) if entry.bytes <= MAX_IMAGE_BYTES => Ok(Some(EmbedInfo::Image {
            path: path.to_string(),
            media: media.to_owned(),
            data: STANDARD.encode(vault.read(&path)?),
        })),
        _ => Ok(file()),
    }
}

/// The kind of image a file is, by its name.
fn media(name: &str) -> Option<&'static str> {
    Some(match name.rsplit_once('.')?.1.to_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "avif" => "image/avif",
        "bmp" => "image/bmp",
        "svg" => "image/svg+xml",
        _ => return None,
    })
}
