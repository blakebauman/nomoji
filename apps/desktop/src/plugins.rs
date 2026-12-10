//! Which plugins may run, what they consist of, and what they do to the vault.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::{fs, io};

use jiff::SignedDuration;
use nomoji_agents::{Tool, ToolError};
use nomoji_bindings::{
    IpcError, NoteContent, PluginInfo, PluginState, PluginToolInfo, PluginWrite,
};
use nomoji_turn::{
    Actor, AgentWrite, Budget, Edit, Gates, Glob, Grant, Memo, PluginFiles, Session, SessionError,
    TurnRequest, Wrote,
};
use nomoji_vault::{ContentHash, VaultPath};
use serde::Deserialize;
use serde_json::Value;
use tauri::State;

use crate::PluginCalled;
use crate::agents::Agents;
use crate::settings;
use crate::workspace::{Workspace, lock};

/// The version of the API that plugins are written for.
const API_VERSION: u32 = 1;
const MAIN: &str = "main.js";
const MAX_DATA: usize = 5 * 1024 * 1024;
/// How long a plugin may take to answer an agent.
const PATIENCE: Duration = Duration::from_secs(30);
const MAX_TOOLS: usize = 100;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    id: String,
    name: String,
    version: String,
    #[serde(default)]
    description: String,
    api_version: u32,
}

/// The hashes of the plugins that the user has allowed, by the vault's path and the plugin's id.
type Allowed = BTreeMap<String, BTreeMap<String, String>>;

pub struct Plugins {
    /// Where their files are served.
    origin: String,
    /// `None` if the system has nowhere to keep it.
    file: Option<PathBuf>,
    allowed: Mutex<Allowed>,
    /// The files of those that may run now, by id and hash.
    served: Mutex<BTreeMap<(String, String), PluginFiles>>,
}

impl Plugins {
    pub fn new(folder: Option<PathBuf>, origin: String) -> Self {
        let file = folder.map(|folder| folder.join("plugins.json"));
        let json = file.as_deref().and_then(|file| fs::read(file).ok()).unwrap_or_default();
        // A damaged one allows nothing.
        let allowed = Mutex::new(serde_json::from_slice(&json).unwrap_or_default());
        Self { origin, file, allowed, served: Mutex::default() }
    }

    /// Every plugin in the open vault. From now on, serves the files of those that may run.
    fn list(&self, workspace: &Workspace) -> Result<Vec<PluginInfo>, IpcError> {
        let (vault, found) = workspace.with(|session| {
            Ok::<_, SessionError>((settings::key(session.vault().root()), session.plugins()?))
        })?;
        let allowed = lock(&self.allowed).get(&vault).cloned().unwrap_or_default();
        let mut served = BTreeMap::new();
        let mut list = Vec::new();
        for (id, files) in found {
            let files = files.ok_or("It is too large.".to_owned());
            let read = files.and_then(|files| Ok((manifest(&id, &files)?, files)));
            let (manifest, files) = match read {
                Ok(read) => read,
                Err(message) => {
                    list.push(PluginInfo {
                        name: id.clone(),
                        id,
                        version: String::new(),
                        description: String::new(),
                        hash: String::new(),
                        state: PluginState::Broken { message },
                    });
                    continue;
                }
            };
            let hash = hash(&files);
            let state = match allowed.get(&id) {
                None => PluginState::Off,
                Some(allowed) if *allowed != hash => PluginState::Changed,
                Some(_) => {
                    served.insert((id.clone(), hash.clone()), files);
                    PluginState::On { url: format!("{}/{id}/{hash}/{MAIN}", self.origin) }
                }
            };
            let Manifest { name, version, description, .. } = manifest;
            list.push(PluginInfo { id, name, version, description, hash, state });
        }
        *lock(&self.served) = served;
        Ok(list)
    }

    /// Allows a plugin for as long as its files stay the same, or with `None`, no longer.
    fn allow(&self, workspace: &Workspace, id: &str, hash: Option<String>) -> Result<(), IpcError> {
        let vault = workspace
            .with(|session| Ok::<_, SessionError>(settings::key(session.vault().root())))?;
        let mut allowed = lock(&self.allowed);
        let mut new = allowed.clone();
        let plugins = new.entry(vault).or_default();
        match hash {
            Some(hash) => drop(plugins.insert(id.to_owned(), hash)),
            None => drop(plugins.remove(id)),
        }
        if let Some(file) = &self.file {
            write(file, &new).map_err(|error| IpcError::other(&error))?;
        }
        *allowed = new;
        Ok(())
    }

    /// A file of a plugin that may run, by its address without the origin.
    pub fn file(&self, path: &str) -> Option<Vec<u8>> {
        let (id, rest) = path.trim_start_matches('/').split_once('/')?;
        let (hash, name) = rest.split_once('/')?;
        lock(&self.served).get(&(id.to_owned(), hash.to_owned()))?.get(name).cloned()
    }

    /// Fails unless a plugin may run.
    fn check(&self, id: &str) -> Result<(), IpcError> {
        match lock(&self.served).keys().any(|(other, _)| other == id) {
            true => Ok(()),
            false => Err(IpcError::other(&format!("The plugin {id} is not switched on."))),
        }
    }
}

fn write(file: &Path, allowed: &Allowed) -> io::Result<()> {
    settings::write(file, &serde_json::to_vec_pretty(allowed)?)
}

fn manifest(id: &str, files: &PluginFiles) -> Result<Manifest, String> {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    if id.len() > 40 || !id.chars().all(allowed) {
        return Err(
            "Its folder\u{2019}s name can have only lowercase letters, digits and hyphens.".into(),
        );
    }
    let json = files.get("manifest.json").ok_or("It has no manifest.json.")?;
    let manifest: Manifest = serde_json::from_slice(json)
        .map_err(|error| format!("Its manifest.json can\u{2019}t be read: {error}"))?;
    if manifest.id != id {
        return Err(format!("Its folder should be called {}.", manifest.id));
    }
    if manifest.api_version != API_VERSION {
        return Err(format!(
            "It is for version {} of plugins, and this is {API_VERSION}.",
            manifest.api_version
        ));
    }
    if !files.contains_key(MAIN) {
        return Err(format!("It has no {MAIN}."));
    }
    Ok(manifest)
}

fn hash(files: &PluginFiles) -> String {
    let mut all = Vec::new();
    for (name, bytes) in files {
        // With their lengths, so that no two sets of files come to the same.
        for part in [name.as_bytes(), bytes] {
            all.extend((part.len() as u64).to_le_bytes());
            all.extend(part);
        }
    }
    ContentHash::of(&all).to_string()
}

/// What kind of file to say that a plugin's file is.
pub fn media(name: &str) -> &'static str {
    match name.rsplit_once('.').map(|(_, extension)| extension) {
        Some("js" | "mjs") => "text/javascript",
        Some("json") => "application/json",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}

#[tauri::command(async)]
#[specta::specta]
pub fn plugins(
    workspace: State<'_, Workspace>,
    plugins: State<'_, Plugins>,
) -> Result<Vec<PluginInfo>, IpcError> {
    plugins.list(&workspace)
}

/// Lets a plugin run, as long as its files are those with `hash`, or with `null`, no longer.
#[tauri::command(async)]
#[specta::specta]
pub fn allow_plugin(
    workspace: State<'_, Workspace>,
    plugins: State<'_, Plugins>,
    id: String,
    hash: Option<String>,
) -> Result<(), IpcError> {
    plugins.allow(&workspace, &id, hash)
}

/// What a plugin has saved, as JSON.
#[tauri::command(async)]
#[specta::specta]
pub fn plugin_data(
    workspace: State<'_, Workspace>,
    plugins: State<'_, Plugins>,
    id: String,
) -> Result<Option<String>, IpcError> {
    plugins.check(&id)?;
    let json = workspace.with(|session| session.plugin_data(&id))?;
    Ok(json.and_then(|json| String::from_utf8(json).ok()))
}

#[tauri::command(async)]
#[specta::specta]
pub fn save_plugin_data(
    workspace: State<'_, Workspace>,
    plugins: State<'_, Plugins>,
    id: String,
    json: String,
) -> Result<(), IpcError> {
    plugins.check(&id)?;
    if json.len() > MAX_DATA {
        return Err(IpcError::other(&"A plugin can save at most 5 MB."));
    }
    workspace.with(|session| session.save_plugin_data(&id, json.as_bytes()))
}

/// Reads a note without opening it.
#[tauri::command(async)]
#[specta::specta]
pub fn read_note(workspace: State<'_, Workspace>, path: String) -> Result<NoteContent, IpcError> {
    let path = VaultPath::new(&path)?;
    let vault = workspace.with(|session| Ok::<_, IpcError>(session.vault().clone()))?;
    let bytes = vault.read(&path)?;
    let hash = ContentHash::of(&bytes).to_string();
    let content = String::from_utf8(bytes).map_err(|_| SessionError::NotText(path))?;
    Ok(NoteContent { content, hash })
}

fn actor(id: &str) -> Actor {
    Actor::Agent(format!("plugin:{id}"))
}

/// Gives a plugin a turn. `scope` is globs. Fails if anyone else has a turn there.
#[tauri::command(async)]
#[specta::specta]
pub fn begin_plugin_turn(
    workspace: State<'_, Workspace>,
    plugins: State<'_, Plugins>,
    id: String,
    scope: Vec<String>,
    intent: String,
) -> Result<String, IpcError> {
    plugins.check(&id)?;
    begin(&workspace, &id, &scope, intent)
}

fn begin(
    workspace: &Workspace,
    id: &str,
    scope: &[String],
    intent: String,
) -> Result<String, IpcError> {
    let write = scope.iter().map(|glob| Glob::new(glob)).collect::<Result<Vec<_>, _>>();
    let write = write.map_err(|error| IpcError::other(&error))?;
    if write.is_empty() {
        return Err(IpcError::other(&"a turn needs a scope"));
    }
    let request = TurnRequest {
        actor: actor(id),
        read: Vec::new(),
        write,
        intent,
        budget: Budget {
            files: 1000,
            bytes: 100_000_000,
            time: SignedDuration::from_mins(10),
            tokens: None,
        },
        gates: Gates::NONE,
        replies_to: None,
    };
    match workspace.with_history(|session| session.request_turn(request, false))? {
        Grant::Granted(turn) => Ok(turn),
        Grant::Waiting(_) => Err(IpcError::other(&"this turn has to wait")),
    }
}

fn check_turn(session: &Session, id: &str, turn: &str) -> Result<(), IpcError> {
    let actor = actor(id);
    match session.active_turns().any(|record| record.turn == turn && record.actor == actor) {
        true => Ok(()),
        false => Err(IpcError::other(&"This turn has ended.")),
    }
}

/// Changes a note in a plugin's turn.
#[tauri::command(async)]
#[specta::specta]
pub fn write_as_plugin(
    workspace: State<'_, Workspace>,
    id: String,
    turn: String,
    write: PluginWrite,
) -> Result<(), IpcError> {
    change(&workspace, &id, &turn, write)
}

fn change(workspace: &Workspace, id: &str, turn: &str, write: PluginWrite) -> Result<(), IpcError> {
    let write = match write {
        PluginWrite::Create { path, content } => {
            AgentWrite::Create { path: VaultPath::new(&path)?, content }
        }
        PluginWrite::Edit { path, expected, content } => {
            let expected = expected.parse().map_err(|_| IpcError::other(&"not a hash"))?;
            AgentWrite::Edit(Edit { path: VaultPath::new(&path)?, expected, content })
        }
        PluginWrite::Delete { path } => AgentWrite::Delete { path: VaultPath::new(&path)? },
        PluginWrite::Move { from, to } => {
            let (from, to) = (VaultPath::new(&from)?, VaultPath::new(&to)?);
            let plan = workspace.index(|index| Ok(index.plan_move(&from, &to)))?;
            let links = plan.edits.into_iter().map(|edit| Edit {
                path: edit.path,
                expected: edit.expected,
                content: edit.content,
            });
            AgentWrite::Move { from, to, links: links.collect() }
        }
    };
    workspace.with_agent(|session| -> Result<_, IpcError> {
        check_turn(session, id, turn)?;
        // The user allowed the plugin, so unlike other agents it may change notes that are open.
        let open: Vec<_> = paths(&write)
            .into_iter()
            .filter(|path| session.lease_holder(path).is_some())
            .cloned()
            .collect();
        for path in &open {
            session.close_note(path)?;
        }
        let result = session.write_as(turn, &write);
        for path in &open {
            // It may be gone now. The window will find that out.
            let _ = session.open_note(path);
        }
        match result? {
            Wrote::Done(_) => Ok(()),
            Wrote::Waiting(_) => Err(IpcError::other(&"this change needs approval")),
        }
    })
}

/// The notes that a change is to.
fn paths(write: &AgentWrite) -> Vec<&VaultPath> {
    match write {
        AgentWrite::Create { path, .. } | AgentWrite::Delete { path } => vec![path],
        AgentWrite::Edit(edit) | AgentWrite::Relink(edit) => vec![&edit.path],
        AgentWrite::Move { from, to, links } => {
            [from, to].into_iter().chain(links.iter().map(|edit| &edit.path)).collect()
        }
    }
}

/// Ends a plugin's turn, with a memo, or if it failed, with why.
#[tauri::command(async)]
#[specta::specta]
pub fn end_plugin_turn(
    workspace: State<'_, Workspace>,
    id: String,
    turn: String,
    memo: Option<String>,
    failure: Option<String>,
) -> Result<(), IpcError> {
    end(&workspace, &id, &turn, memo, failure)
}

fn end(
    workspace: &Workspace,
    id: &str,
    turn: &str,
    memo: Option<String>,
    failure: Option<String>,
) -> Result<(), IpcError> {
    workspace.with_agent(|session| -> Result<_, IpcError> {
        check_turn(session, id, turn)?;
        match failure {
            Some(why) => session.abandon_turn(turn, &why)?,
            None => {
                let body = memo.filter(|memo| !memo.trim().is_empty());
                let body = body.unwrap_or_else(|| "The plugin left no memo.".to_owned());
                let memo =
                    Memo { body, links_added: Vec::new(), open_questions: Vec::new(), next: None };
                session.complete_turn(turn, &memo)?;
            }
        }
        Ok(())
    })
}

/// Tells the window that an agent has called a plugin's tool.
type Tell = Box<dyn Fn(PluginCalled) + Send + Sync>;

/// The tools that plugins in the window offer to agents.
pub struct Tools {
    tell: Tell,
    state: Mutex<ToolState>,
    patience: Duration,
}

#[derive(Default)]
struct ToolState {
    list: Vec<Tool>,
    waiting: BTreeMap<u32, Call>,
    last: u32,
}

/// A call that has not been answered.
struct Call {
    agent: String,
    tool: String,
    answer: Sender<Result<Value, String>>,
}

const STOPPED: &str = "it was switched off";

impl Tools {
    pub fn new(tell: impl Fn(PluginCalled) + Send + Sync + 'static) -> Self {
        Self { tell: Box::new(tell), state: Mutex::default(), patience: PATIENCE }
    }

    /// Replaces all the tools.
    pub fn set(&self, list: Vec<Tool>) {
        let mut state = lock(&self.state);
        state.list = list;
        let ToolState { list, waiting, .. } = &mut *state;
        let gone = waiting.extract_if(.., |_, call| !list.iter().any(|t| t.name == call.tool));
        for (_, call) in gone {
            // Nobody may be waiting any more.
            let _ = call.answer.send(Err(STOPPED.to_owned()));
        }
    }

    fn finish(&self, call: u32, result: Result<Value, String>) {
        if let Some(call) = lock(&self.state).waiting.remove(&call) {
            let _ = call.answer.send(result);
        }
    }

    /// The agent that made a call, if it has not been answered.
    fn agent(&self, call: u32) -> Option<String> {
        lock(&self.state).waiting.get(&call).map(|call| call.agent.clone())
    }
}

impl nomoji_agents::PluginTools for Tools {
    fn list(&self) -> Vec<Tool> {
        lock(&self.state).list.clone()
    }

    fn call(&self, agent: &str, tool: &str, given: &Value) -> Result<Value, ToolError> {
        let (send, receive) = mpsc::channel();
        let call = {
            let mut state = lock(&self.state);
            if !state.list.iter().any(|other| other.name == tool) {
                return Err(ToolError::NoSuchTool(tool.to_owned()));
            }
            state.last += 1;
            let call = state.last;
            let (agent, tool) = (agent.to_owned(), tool.to_owned());
            state.waiting.insert(call, Call { agent, tool, answer: send });
            call
        };
        (self.tell)(PluginCalled {
            call,
            agent: agent.to_owned(),
            tool: tool.to_owned(),
            arguments: given.to_string(),
        });
        let result = receive.recv_timeout(self.patience);
        lock(&self.state).waiting.remove(&call);
        match result {
            Ok(result) => result.map_err(ToolError::Plugin),
            Err(RecvTimeoutError::Timeout) => Err(ToolError::Plugin("it took too long".into())),
            Err(RecvTimeoutError::Disconnected) => Err(ToolError::Plugin(STOPPED.into())),
        }
    }
}

/// Replaces all the tools that plugins offer to agents.
#[tauri::command]
#[specta::specta]
pub fn set_plugin_tools(
    offered: State<'_, Arc<Tools>>,
    tools: Vec<PluginToolInfo>,
) -> Result<(), IpcError> {
    if tools.len() > MAX_TOOLS {
        return Err(IpcError::other(&"plugins offer too many tools"));
    }
    let tools = tools.into_iter().map(tool).collect::<Result<_, _>>();
    offered.set(tools.map_err(|error| IpcError::other(&error))?);
    Ok(())
}

fn tool(info: PluginToolInfo) -> Result<Tool, String> {
    let PluginToolInfo { name, description, arguments, read_only } = info;
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_".contains(c);
    // What models accept.
    if name.len() > 64 || !name.chars().all(allowed) || !name.contains("__") {
        return Err(format!("not a name for a tool: {name}"));
    }
    let arguments: Value = serde_json::from_str(&arguments).map_err(|error| error.to_string())?;
    if arguments["type"] != "object" {
        return Err(format!("the arguments of {name} must be an object"));
    }
    let (name, description) = (name.into(), description.into());
    Ok(Tool { name, description, arguments, read_only, destructive: false })
}

/// Answers an agent that called a plugin's tool. `result` is JSON.
#[tauri::command]
#[specta::specta]
pub fn finish_plugin_call(
    offered: State<'_, Arc<Tools>>,
    call: u32,
    result: Option<String>,
    failure: Option<String>,
) {
    let result = match failure {
        Some(why) => Err(why),
        None => serde_json::from_str(result.as_deref().unwrap_or("null"))
            .map_err(|error| error.to_string()),
    };
    offered.finish(call, result);
}

/// Uses one of NOMOJI's own tools as the agent that made a call, until that has been answered.
/// Gives JSON.
#[tauri::command(async)]
#[specta::specta]
pub fn call_tool_as_agent(
    offered: State<'_, Arc<Tools>>,
    agents: State<'_, Agents>,
    call: u32,
    tool: String,
    given: String,
) -> Result<String, IpcError> {
    let agent = offered.agent(call).ok_or_else(|| IpcError::other(&"This call has ended."))?;
    if tool.contains("__") {
        return Err(IpcError::other(&"A plugin can't call other plugins' tools."));
    }
    let given = serde_json::from_str(&given).map_err(|error| IpcError::other(&error))?;
    let result = agents.call(&agent, &tool, &given)?;
    Ok(result.to_string())
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use nomoji_agents::PluginTools as _;
    use nomoji_turn::Session;

    use super::*;
    use crate::workspace::Events;

    const MANIFEST: &str = r#"{ "id": "a", "name": "A", "version": "1", "apiVersion": 1 }"#;

    struct Fixture {
        dir: tempfile::TempDir,
        config: tempfile::TempDir,
        workspace: Workspace,
        plugins: Plugins,
    }

    fn plugins(config: &Path) -> Plugins {
        Plugins::new(Some(config.to_owned()), "plugin://x".into())
    }

    impl Fixture {
        fn new() -> Self {
            let events = Events {
                changed: Box::new(|_| {}),
                failed: Box::new(|_| {}),
                progress: Box::new(|_| {}),
                indexed: Box::new(|| {}),
                history: Box::new(|| {}),
            };
            let workspace = Workspace::new(|_| Ok(()), 100, || None, events);
            let dir = tempfile::tempdir().unwrap();
            let config = tempfile::tempdir().unwrap();
            let plugins = plugins(config.path());
            let f = Self { dir, config, workspace, plugins };
            f.write("a/manifest.json", MANIFEST);
            f.write("a/main.js", "1");
            f.workspace.open(f.dir.path(), true).unwrap();
            f
        }

        fn write(&self, name: &str, text: &str) {
            let file = self.dir.path().join(".nomoji/plugins").join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }

        fn only(&self) -> PluginInfo {
            let [info] = self.plugins.list(&self.workspace).unwrap().try_into().unwrap();
            info
        }

        fn allow(&self) -> String {
            self.plugins.allow(&self.workspace, "a", Some(self.only().hash)).unwrap();
            let PluginState::On { url } = self.only().state else { panic!("off") };
            url
        }

        fn session<T>(&self, action: impl FnOnce(&mut Session) -> T) -> T {
            self.workspace.with(|session| Ok::<_, IpcError>(action(session))).unwrap()
        }

        fn disk(&self, name: &str) -> String {
            fs::read_to_string(self.dir.path().join(name)).unwrap()
        }
    }

    #[test]
    fn a_plugin_runs_only_as_the_user_allowed_it() {
        let f = Fixture::new();
        assert_eq!(f.only().state, PluginState::Off);
        assert!(f.plugins.check("a").is_err());

        let url = f.allow();
        let path = url.strip_prefix("plugin://x").unwrap();
        assert_eq!(f.plugins.file(path).unwrap(), b"1");
        assert_eq!(f.plugins.file(&path.replace("main.js", "other.js")), None);
        assert_eq!(f.plugins.file(&path.replace("main.js", "../a/main.js")), None);
        assert!(f.plugins.check("a").is_ok());
        // What is served is what was allowed, even once it has changed.
        f.write("a/other.js", "2");
        assert_eq!(f.plugins.file(&path.replace("main.js", "other.js")), None);
        assert_eq!(f.only().state, PluginState::Changed);
        assert_eq!(f.plugins.file(path), None);

        f.allow();
        // It is remembered, but not in the vault.
        let again = plugins(f.config.path());
        let [info] = again.list(&f.workspace).unwrap().try_into().unwrap();
        assert!(matches!(info.state, PluginState::On { .. }));
        f.plugins.allow(&f.workspace, "a", None).unwrap();
        assert_eq!(f.only().state, PluginState::Off);
    }

    #[test]
    fn a_plugin_allowed_in_one_vault_is_off_in_another() {
        let f = Fixture::new();
        f.allow();
        let other = Fixture::new();
        let [info] = f.plugins.list(&other.workspace).unwrap().try_into().unwrap();
        assert_eq!(info.state, PluginState::Off);
    }

    #[test]
    fn plugins_that_cannot_be_used_say_why() {
        let f = Fixture::new();
        for (manifest, why) in [
            ("{", "can\u{2019}t be read"),
            (&*MANIFEST.replace("\"a\"", "\"b\""), "should be called b"),
            (&*MANIFEST.replace("Version\": 1", "Version\": 2"), "version 2"),
        ] {
            f.write("a/manifest.json", manifest);
            let PluginState::Broken { message } = f.only().state else { panic!("{manifest}") };
            assert!(message.contains(why), "{message}");
        }
        f.write("a/manifest.json", MANIFEST);
        f.write("a/big.js", &"x".repeat(21 * 1024 * 1024));
        assert!(matches!(f.only().state, PluginState::Broken { .. }));
    }

    #[test]
    fn a_plugin_changes_notes_in_its_turn_even_open_ones() {
        let f = Fixture::new();
        let path = VaultPath::new("n.md").unwrap();
        let note = f.session(|session| {
            session.create_note(&path, "mine\n").unwrap();
            session.open_note(&path).unwrap()
        });
        let turn = begin(&f.workspace, "a", &["*.md".into()], "Tidy".into()).unwrap();
        // Nobody else does.
        assert!(begin(&f.workspace, "b", &["n.md".into()], "x".into()).is_err());
        let edit = || PluginWrite::Edit {
            path: "n.md".into(),
            expected: note.hash.to_string(),
            content: "plugin\n".into(),
        };
        assert!(change(&f.workspace, "b", &turn, edit()).is_err());
        change(&f.workspace, "a", &turn, edit()).unwrap();
        assert_eq!(f.disk("n.md"), "plugin\n");
        // What the user had is stale now, so nothing can be lost.
        f.session(|session| {
            assert!(session.save_note(&path, "more\n", note.hash).is_err());
            let note = session.open_note(&path).unwrap();
            session.save_note(&path, "more\n", note.hash).unwrap();
        });
        // Only where it said.
        let create = PluginWrite::Create { path: "x/y.md".into(), content: String::new() };
        assert!(change(&f.workspace, "a", &turn, create).is_err());
        end(&f.workspace, "a", &turn, Some("Done".into()), None).unwrap();
        assert!(change(&f.workspace, "a", &turn, edit()).is_err());
    }

    fn offer(tools: &Tools) {
        let info = PluginToolInfo {
            name: "a__t".into(),
            description: String::new(),
            arguments: r#"{"type":"object"}"#.into(),
            read_only: true,
        };
        tools.set(vec![tool(info).unwrap()]);
    }

    #[test]
    fn agents_get_what_a_plugins_tool_answers() {
        let (send, receive) = mpsc::channel();
        let tools = Arc::new(Tools::new(move |called| send.send(called).unwrap()));
        offer(&tools);
        let answering = tools.clone();
        std::thread::spawn(move || {
            for called in receive {
                assert_eq!(answering.agent(called.call).as_deref(), Some("x"));
                let given: Value = serde_json::from_str(&called.arguments).unwrap();
                let result = if given["fail"] == true { Err("no".into()) } else { Ok(given) };
                answering.finish(called.call, result);
                assert_eq!(answering.agent(called.call), None);
            }
        });
        let given = serde_json::json!({ "n": 1 });
        assert_eq!(tools.call("x", "a__t", &given).unwrap(), given);
        let failed = tools.call("x", "a__t", &serde_json::json!({ "fail": true })).unwrap_err();
        assert_eq!(failed.kind(), "pluginFailed");
        assert_eq!(tools.call("x", "a__u", &given).unwrap_err().kind(), "noSuchTool");
    }

    #[test]
    fn agents_do_not_wait_for_ever() {
        let mut tools = Tools::new(|_| {});
        tools.patience = Duration::from_millis(50);
        offer(&tools);
        assert!(tools.call("x", "a__t", &Value::Null).is_err());

        tools.patience = Duration::from_secs(60);
        let tools = Arc::new(tools);
        let stopping = tools.clone();
        std::thread::spawn(move || {
            while stopping.agent(2).is_none() {
                std::thread::yield_now();
            }
            stopping.set(Vec::new());
        });
        let began = Instant::now();
        assert!(tools.call("x", "a__t", &Value::Null).is_err());
        assert!(began.elapsed() < Duration::from_secs(30));
    }

    #[test]
    fn tools_need_names_that_models_accept() {
        let info = |name: &str, arguments: &str| PluginToolInfo {
            name: name.into(),
            description: String::new(),
            arguments: arguments.into(),
            read_only: true,
        };
        let object = r#"{"type":"object"}"#;
        assert!(tool(info("word-count__count_words", object)).is_ok());
        for bad in ["search", "a__b c", "a__B", &"a__".repeat(30)] {
            assert!(tool(info(bad, object)).is_err(), "{bad}");
        }
        assert!(tool(info("a__b", "{}")).is_err());
        assert!(tool(info("a__b", "{")).is_err());
    }
}
