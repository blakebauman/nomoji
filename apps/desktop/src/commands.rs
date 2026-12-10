use std::collections::BTreeMap;
use std::path::Path;

use nomoji_bindings::{
    AgentInfo, AgentSettings, AppInfo, ApprovalInfo, Backlinks, ConnectionInfo, Draft, EntryInfo,
    GraphInfo, HighlightInfo, IpcError, LinkDestination, LinksToUpdate, NoteContent, RevertChoice,
    RevertInfo, RunInfo, SearchResults, TagInfo, TouchInfo, TurnDetails, TurnInfo, TurnPage,
    VaultInfo,
};
use nomoji_markdown::LinkKind;
use nomoji_turn::{Session, SessionError, TurnRecord};
use nomoji_vault::{ContentHash, VaultPath};
use tauri::State;

use crate::agents::Agents;
use crate::recent::Recent;
use crate::workspace::Workspace;

/// How many notes a search shows.
const SEARCH_LIMIT: usize = 50;

/// How many turns to show at once.
const TURN_LIMIT: usize = 50;

/// How many of a turn's files to show in a list, and on its own.
const LISTED_FILES: usize = 5;
const SHOWN_FILES: usize = 100;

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
    agents: State<'_, Agents>,
    path: String,
    allow_large: bool,
) -> Result<VaultInfo, IpcError> {
    let opened = workspace.open(Path::new(&path), allow_large);
    // Failing can close the last one.
    agents.follow(&workspace);
    opened?;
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
pub fn plain(path: &str) -> String {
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
pub fn close_vault(workspace: State<'_, Workspace>, agents: State<'_, Agents>) {
    workspace.close();
    agents.follow(&workspace);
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

/// Every note, and how they link.
#[tauri::command(async)]
#[specta::specta]
pub fn graph(workspace: State<'_, Workspace>) -> Result<GraphInfo, IpcError> {
    Ok(workspace.index(|index| Ok(index.graph()))?.into())
}

/// The last time agents changed each note that they did.
#[tauri::command(async)]
#[specta::specta]
pub fn agent_touches(workspace: State<'_, Workspace>) -> Result<Vec<TouchInfo>, IpcError> {
    let found = workspace.with_history(|session| session.agent_touches())?;
    Ok(found.into_iter().map(Into::into).collect())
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

fn describe(
    session: &mut Session,
    record: TurnRecord,
    limit: usize,
) -> Result<TurnInfo, SessionError> {
    let awaits_review = session.awaits_review(&record)?;
    let reply = session.replies()?.get(&record.turn).cloned();
    Ok(TurnInfo::new(record, limit, awaits_review, reply))
}

/// What has happened in the vault or to one file, starting before the turn `before`.
#[tauri::command(async)]
#[specta::specta]
pub fn turns(
    workspace: State<'_, Workspace>,
    path: Option<String>,
    before: Option<String>,
) -> Result<TurnPage, IpcError> {
    let path = path.as_deref().map(VaultPath::new).transpose()?;
    let is_older = |turn: &&TurnRecord| before.as_ref().is_none_or(|before| turn.turn < *before);
    workspace.with_history(|session| -> Result<_, SessionError> {
        let mut turns: Vec<_> = match &path {
            Some(path) => {
                let turns = session.turns_of(path)?;
                turns.iter().filter(is_older).take(TURN_LIMIT + 1).cloned().collect()
            }
            None => {
                let turns = session.turns()?.values().rev();
                turns.filter(is_older).take(TURN_LIMIT + 1).cloned().collect()
            }
        };
        let more = turns.len() > TURN_LIMIT;
        turns.truncate(TURN_LIMIT);
        let turns = turns.into_iter().map(|turn| describe(session, turn, LISTED_FILES));
        Ok(TurnPage { turns: turns.collect::<Result<_, _>>()?, more })
    })
}

#[tauri::command(async)]
#[specta::specta]
pub fn turn_details(workspace: State<'_, Workspace>, id: String) -> Result<TurnDetails, IpcError> {
    workspace.with(|session| -> Result<_, SessionError> {
        let record = session.turn(&id)?;
        let memo = session.memo(&id)?;
        Ok(TurnDetails { turn: describe(session, record, SHOWN_FILES)?, memo })
    })
}

/// Agents' turns that the user has yet to review, newest first.
#[tauri::command(async)]
#[specta::specta]
pub fn unreviewed_turns(workspace: State<'_, Workspace>) -> Result<Vec<TurnInfo>, IpcError> {
    workspace.with_history(|session| -> Result<_, SessionError> {
        let turns = session.unreviewed_turns()?;
        turns.into_iter().map(|turn| describe(session, turn, LISTED_FILES)).collect()
    })
}

#[tauri::command(async)]
#[specta::specta]
pub fn accept_turn(workspace: State<'_, Workspace>, id: String) -> Result<(), IpcError> {
    workspace.with(|session| session.accept_turn(&id))
}

/// Says what an agent should do next. An empty reply withdraws it.
#[tauri::command(async)]
#[specta::specta]
pub fn reply_to_turn(
    workspace: State<'_, Workspace>,
    id: String,
    reply: String,
) -> Result<(), IpcError> {
    workspace.with(|session| session.reply_to_turn(&id, &reply))
}

/// What reverting a turn would do. Changes nothing.
#[tauri::command(async)]
#[specta::specta]
pub fn plan_revert(workspace: State<'_, Workspace>, id: String) -> Result<RevertInfo, IpcError> {
    Ok(workspace.with_history(|session| session.plan_revert(&id))?.into())
}

/// Reverts a turn. `files` is what `plan_revert` returned, with a choice for each conflict.
/// Returns the files that changed at the last moment, which were left alone.
#[tauri::command(async)]
#[specta::specta]
pub fn revert_turn(
    workspace: State<'_, Workspace>,
    id: String,
    files: Vec<RevertChoice>,
) -> Result<Vec<String>, IpcError> {
    let mut seen = Vec::new();
    let mut resolutions = BTreeMap::new();
    for RevertChoice { path, current, resolution } in files {
        let path = VaultPath::new(&path)?;
        let current = current.map(|hash| hash.parse()).transpose();
        seen.push((path.clone(), current.map_err(|error| IpcError::invalid(&error))?));
        resolutions.extend(resolution.map(|resolution| (path, resolution.into())));
    }
    let skipped = workspace.with_history(|session| session.revert(&id, &seen, &resolutions))?;
    Ok(skipped.iter().map(ToString::to_string).collect())
}

/// The lines of a note that agents wrote and the user has not reviewed.
#[tauri::command(async)]
#[specta::specta]
pub fn highlights(
    workspace: State<'_, Workspace>,
    path: String,
) -> Result<Vec<HighlightInfo>, IpcError> {
    let path = VaultPath::new(&path)?;
    let found = workspace.with_history(|session| session.highlights(&path))?;
    Ok(found.into_iter().map(Into::into).collect())
}

/// The agents that can use the open vault.
#[tauri::command(async)]
#[specta::specta]
pub fn agents(
    workspace: State<'_, Workspace>,
    agents: State<'_, Agents>,
) -> Result<Vec<AgentInfo>, IpcError> {
    agents.list(&workspace)
}

#[tauri::command(async)]
#[specta::specta]
pub fn save_agent(
    workspace: State<'_, Workspace>,
    agents: State<'_, Agents>,
    agent: AgentSettings,
    is_new: bool,
) -> Result<(), IpcError> {
    agents.save(&workspace, agent, is_new)
}

/// Removes an agent, after stopping it. What it has done stays.
#[tauri::command(async)]
#[specta::specta]
pub fn remove_agent(
    workspace: State<'_, Workspace>,
    agents: State<'_, Agents>,
    id: String,
) -> Result<(), IpcError> {
    agents.remove(&workspace, &id)
}

/// Lets another program connect as an agent. Says how.
#[tauri::command(async)]
#[specta::specta]
pub fn connect_agent(
    workspace: State<'_, Workspace>,
    agents: State<'_, Agents>,
    id: String,
) -> Result<ConnectionInfo, IpcError> {
    agents.connect(&workspace, &id)
}

/// Keeps other programs from connecting as an agent.
#[tauri::command(async)]
#[specta::specta]
pub fn disconnect_agent(agents: State<'_, Agents>, id: String) -> Result<(), IpcError> {
    agents.disconnect(&id)
}

/// Saves the key for an agent's model, for every agent that uses the same address. Returns whether
/// it outlives the app.
#[tauri::command(async)]
#[specta::specta]
pub fn save_key(
    workspace: State<'_, Workspace>,
    agents: State<'_, Agents>,
    id: String,
    key: String,
) -> Result<bool, IpcError> {
    agents.save_key(&workspace, &id, &key)
}

#[tauri::command(async)]
#[specta::specta]
pub fn remove_key(
    workspace: State<'_, Workspace>,
    agents: State<'_, Agents>,
    id: String,
) -> Result<(), IpcError> {
    agents.remove_key(&workspace, &id)
}

/// Has an agent do something. Returns the run's id at once.
#[tauri::command(async)]
#[specta::specta]
pub fn run_agent(
    workspace: State<'_, Workspace>,
    agents: State<'_, Agents>,
    id: String,
    intent: String,
) -> Result<u32, IpcError> {
    agents.run(&workspace, &id, &intent)
}

/// Stops whatever an agent is doing, and abandons its turn.
#[tauri::command(async)]
#[specta::specta]
pub fn stop_agent(agents: State<'_, Agents>, id: String) -> Result<(), IpcError> {
    agents.stop(&id)
}

/// What the agents that NOMOJI runs have done since the vault was opened, oldest first.
#[tauri::command(async)]
#[specta::specta]
pub fn agent_runs(agents: State<'_, Agents>) -> Result<Vec<RunInfo>, IpcError> {
    agents.list_runs()
}

/// What the user has yet to decide, oldest first.
#[tauri::command(async)]
#[specta::specta]
pub fn approvals(workspace: State<'_, Workspace>) -> Result<Vec<ApprovalInfo>, IpcError> {
    workspace.with(|session| -> Result<_, IpcError> {
        Ok(session.approvals().into_iter().map(Into::into).collect())
    })
}

/// Approves what an agent asked for, and if `all`, anything else like it for the rest of its turn.
#[tauri::command(async)]
#[specta::specta]
pub fn approve(workspace: State<'_, Workspace>, ticket: u32, all: bool) -> Result<(), IpcError> {
    workspace.with_agent(|session| session.approve(ticket.into(), all))
}

#[tauri::command(async)]
#[specta::specta]
pub fn deny(workspace: State<'_, Workspace>, ticket: u32, reason: String) -> Result<(), IpcError> {
    workspace.with_agent(|session| session.deny(ticket.into(), &reason))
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
