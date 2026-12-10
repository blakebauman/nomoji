use std::path::Path;

use nomoji_bindings::{
    AppInfo, Backlinks, Draft, EntryInfo, IpcError, LinkDestination, LinksToUpdate, NoteContent,
    SearchResults, TagInfo, VaultInfo,
};
use nomoji_markdown::LinkKind;
use nomoji_vault::{ContentHash, VaultPath};
use tauri::State;

use crate::recent::Recent;
use crate::workspace::Workspace;

/// How many notes a search shows.
const SEARCH_LIMIT: usize = 50;

// `async` runs a command off the UI thread. They all wait on the disk.

#[tauri::command]
#[specta::specta]
pub fn app_info() -> AppInfo {
    AppInfo::current()
}

/// Asks the user for a folder. `null` if they cancel.
#[tauri::command(async)]
#[specta::specta]
pub fn pick_folder(workspace: State<'_, Workspace>) -> Option<String> {
    workspace.pick().map(|folder| folder.to_string_lossy().into_owned())
}

/// Opens a folder as a vault. Fails with `largeFolder` if it is new and has a lot of files, unless
/// `allow_large`.
#[tauri::command(async)]
#[specta::specta]
pub fn open_vault(
    workspace: State<'_, Workspace>,
    recent: State<'_, Recent>,
    path: String,
    allow_large: bool,
) -> Result<VaultInfo, IpcError> {
    workspace.open(Path::new(&path), allow_large)?;
    let vault = current(&workspace)?;
    recent.add(Path::new(&vault.path));
    Ok(vault)
}

/// Makes an `open_vault` that is still running fail with `cancelled`.
#[tauri::command]
#[specta::specta]
pub fn cancel_open(workspace: State<'_, Workspace>) {
    workspace.cancel_open();
}

/// The vault that is already open, if any.
#[tauri::command(async)]
#[specta::specta]
pub fn current_vault(workspace: State<'_, Workspace>) -> Option<VaultInfo> {
    current(&workspace).ok()
}

fn current(workspace: &Workspace) -> Result<VaultInfo, IpcError> {
    workspace.with(|session| -> Result<_, IpcError> { Ok(info(session.vault().root())) })
}

fn info(root: &Path) -> VaultInfo {
    let name = root.file_name().unwrap_or(root.as_os_str());
    VaultInfo { name: name.to_string_lossy().into_owned(), path: plain(&root.to_string_lossy()) }
}

/// The path as people write it. Resolving a path on Windows gives `\\?\C:\Notes`.
fn plain(path: &str) -> String {
    match path.strip_prefix(r"\\?\") {
        Some(rest) => match rest.strip_prefix(r"UNC\") {
            Some(share) => format!(r"\\{share}"),
            None => rest.to_owned(),
        },
        None => path.to_owned(),
    }
}

/// The vaults opened most recently, newest first.
#[tauri::command(async)]
#[specta::specta]
pub fn recent_vaults(recent: State<'_, Recent>) -> Vec<VaultInfo> {
    recent.list().iter().map(|root| info(root)).collect()
}

#[tauri::command(async)]
#[specta::specta]
pub fn close_vault(workspace: State<'_, Workspace>) {
    workspace.close();
}

#[tauri::command(async)]
#[specta::specta]
pub fn list_entries(workspace: State<'_, Workspace>) -> Result<Vec<EntryInfo>, IpcError> {
    let scan = workspace.with(|session| session.vault().scan())?;
    Ok(scan.entries.into_iter().map(Into::into).collect())
}

#[tauri::command(async)]
#[specta::specta]
pub fn open_note(workspace: State<'_, Workspace>, path: String) -> Result<NoteContent, IpcError> {
    let path = VaultPath::new(&path)?;
    Ok(workspace.with(|session| session.open_note(&path))?.into())
}

/// Saves an open note if the disk still holds the content `expected` identifies. Returns the hash
/// to expect next time.
#[tauri::command(async)]
#[specta::specta]
pub fn save_note(
    workspace: State<'_, Workspace>,
    path: String,
    content: String,
    expected: String,
) -> Result<String, IpcError> {
    let path = VaultPath::new(&path)?;
    let expected: ContentHash = expected.parse().map_err(|error| IpcError::invalid(&error))?;
    let hash = workspace.with(|session| session.save_note(&path, &content, expected))?;
    Ok(hash.to_string())
}

#[tauri::command(async)]
#[specta::specta]
pub fn close_note(workspace: State<'_, Workspace>, path: String) -> Result<(), IpcError> {
    let path = VaultPath::new(&path)?;
    workspace.with(|session| session.close_note(&path))
}

/// Keeps text that cannot be saved to its note yet, so that it outlives the app.
#[tauri::command(async)]
#[specta::specta]
pub fn save_draft(
    workspace: State<'_, Workspace>,
    path: String,
    content: String,
) -> Result<(), IpcError> {
    let path = VaultPath::new(&path)?;
    workspace.with(|session| session.save_draft(&path, &content))
}

#[tauri::command(async)]
#[specta::specta]
pub fn remove_draft(workspace: State<'_, Workspace>, path: String) -> Result<(), IpcError> {
    let path = VaultPath::new(&path)?;
    workspace.with(|session| session.remove_draft(&path))
}

#[tauri::command(async)]
#[specta::specta]
pub fn drafts(workspace: State<'_, Workspace>) -> Result<Vec<Draft>, IpcError> {
    let drafts = workspace.with(|session| session.drafts())?;
    Ok(drafts.into_iter().map(|(path, content)| Draft { path, content }).collect())
}

#[tauri::command(async)]
#[specta::specta]
pub fn create_note(workspace: State<'_, Workspace>, path: String) -> Result<(), IpcError> {
    let path = VaultPath::new(&path)?;
    workspace.with(|session| session.create_note(&path, ""))
}

#[tauri::command(async)]
#[specta::specta]
pub fn create_folder(workspace: State<'_, Workspace>, path: String) -> Result<(), IpcError> {
    let path = VaultPath::new(&path)?;
    workspace.with(|session| session.create_folder(&path))
}

/// Moves a file or folder. Returns the notes whose links should have been updated but were not,
/// because another program changed them.
#[tauri::command(async)]
#[specta::specta]
pub fn move_entry(
    workspace: State<'_, Workspace>,
    from: String,
    to: String,
    update_links: bool,
) -> Result<Vec<String>, IpcError> {
    let (from, to) = (VaultPath::new(&from)?, VaultPath::new(&to)?);
    let skipped = workspace.move_entry(&from, &to, update_links)?;
    Ok(skipped.iter().map(ToString::to_string).collect())
}

/// The links that moving a file or folder would break.
#[tauri::command(async)]
#[specta::specta]
pub fn links_to_update(
    workspace: State<'_, Workspace>,
    from: String,
    to: String,
) -> Result<LinksToUpdate, IpcError> {
    let (from, to) = (VaultPath::new(&from)?, VaultPath::new(&to)?);
    Ok(workspace.index(|index| Ok(index.plan_move(&from, &to)))?.into())
}

/// Finds notes: see `nomoji_index` for what `query` can hold.
#[tauri::command(async)]
#[specta::specta]
pub fn search(workspace: State<'_, Workspace>, query: String) -> Result<SearchResults, IpcError> {
    Ok(workspace.index(|index| index.search(&query, SEARCH_LIMIT))?.into())
}

/// Every tag in the vault, in alphabetical order.
#[tauri::command(async)]
#[specta::specta]
pub fn tags(workspace: State<'_, Workspace>) -> Result<Vec<TagInfo>, IpcError> {
    let tags = workspace.index(|index| Ok(index.tags()))?;
    Ok(tags.into_iter().map(Into::into).collect())
}

/// The notes that refer to a note.
#[tauri::command(async)]
#[specta::specta]
pub fn backlinks(workspace: State<'_, Workspace>, path: String) -> Result<Backlinks, IpcError> {
    let path = VaultPath::new(&path)?;
    Ok(workspace.index(|index| index.backlinks(&path))?.into())
}

/// Where a link in the note `from` leads. `null` if that does not exist.
#[tauri::command(async)]
#[specta::specta]
pub fn resolve_link(
    workspace: State<'_, Workspace>,
    from: String,
    target: String,
    wiki: bool,
) -> Result<Option<LinkDestination>, IpcError> {
    let from = VaultPath::new(&from)?;
    let kind = if wiki { LinkKind::Wiki } else { LinkKind::Markdown };
    let found = workspace.index(|index| Ok(index.destination(kind, &target, &from)))?;
    Ok(found.map(Into::into))
}

#[tauri::command(async)]
#[specta::specta]
pub fn trash_entry(workspace: State<'_, Workspace>, path: String) -> Result<(), IpcError> {
    let path = VaultPath::new(&path)?;
    workspace.with(|session| session.trash_entry(&path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_paths_lose_their_prefix() {
        assert_eq!(plain(r"\\?\C:\Notes"), r"C:\Notes");
        assert_eq!(plain(r"\\?\UNC\server\Notes"), r"\\server\Notes");
        assert_eq!(plain("/Users/me/Notes"), "/Users/me/Notes");
    }
}
