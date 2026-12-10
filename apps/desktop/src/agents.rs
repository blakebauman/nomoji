//! Runs agents, and lets other programs connect as them.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use nomoji_agents::{AgentConfig, Provider, Runs, Server, Toolbox, host, load, save};
use nomoji_bindings::{AgentInfo, AgentSettings, ConnectionInfo, IpcError, RunInfo};
use nomoji_turn::Actor;
use serde_json::Value;

use crate::commands::plain;
use crate::keys::Keys;
use crate::plugins::Tools;
use crate::settings::{self, Settings, SettingsFile};
use crate::workspace::{AgentAccess, Workspace, lock};

pub struct Agents {
    settings: SettingsFile,
    keys: Keys,
    current: Mutex<Option<Current>>,
    plugins: Arc<Tools>,
    on_change: Arc<dyn Fn() + Send + Sync>,
}

/// What belongs to the open vault.
struct Current {
    access: AgentAccess,
    toolbox: Arc<Toolbox>,
    runs: Arc<Runs>,
    /// Runs only once there is an agent to connect.
    server: Option<Server>,
    /// The agent that each token is for.
    tokens: Arc<Mutex<BTreeMap<String, String>>>,
}

fn other(error: impl ToString) -> IpcError {
    IpcError::other(&error)
}

impl Agents {
    /// `keychain` is whether to keep keys in the system's keychain.
    pub fn new(
        folder: Option<PathBuf>,
        keychain: bool,
        plugins: Arc<Tools>,
        on_change: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        Self {
            settings: SettingsFile::new(folder),
            keys: Keys::new(keychain),
            current: Mutex::default(),
            plugins,
            on_change: Arc::new(on_change),
        }
    }

    /// Serves whichever vault is open now. Call whenever that may have changed.
    pub fn follow(&self, workspace: &Workspace) {
        let mut current = lock(&self.current);
        let access = workspace.agent_access();
        if let (Some(current), Some(access)) = (&*current, &access)
            && current.access.is_same(access)
        {
            return;
        }
        // They belong to the vault that was open.
        self.plugins.set(Vec::new());
        *current = access.map(|access| {
            let toolbox = Toolbox::new(access.clone()).with_plugins(self.plugins.clone());
            let toolbox = Arc::new(toolbox);
            let on_change = self.on_change.clone();
            let runs = Arc::new(Runs::new(toolbox.clone(), move || on_change()));
            let mut current =
                Current { access, toolbox, runs, server: None, tokens: Arc::default() };
            // If this fails, connecting an agent tries again, and can say so.
            let _ = self.serve(&mut current);
            current
        });
    }

    /// Makes the server match the settings.
    fn serve(&self, current: &mut Current) -> io::Result<()> {
        let key = settings::key(&current.access.root);
        let connections = self.settings.get().vaults.remove(&key).unwrap_or_default();
        *lock(&current.tokens) = connections
            .tokens
            .iter()
            .map(|(agent, token)| (token.clone(), agent.clone()))
            .collect();
        if connections.tokens.is_empty() {
            current.server = None;
            return Ok(());
        }
        if current.server.is_none() {
            let tokens = current.tokens.clone();
            let authenticate = Arc::new(move |token: &str| lock(&tokens).get(token).cloned());
            let server = Server::start(current.toolbox.clone(), connections.port, authenticate)?;
            let port = server.port();
            current.server = Some(server);
            self.settings.update(|settings| settings.vaults.entry(key).or_default().port = port)?;
        }
        Ok(())
    }

    fn with<T>(
        &self,
        action: impl FnOnce(&mut Current) -> Result<T, IpcError>,
    ) -> Result<T, IpcError> {
        lock(&self.current).as_mut().ok_or_else(IpcError::no_vault).and_then(action)
    }

    fn runs(&self) -> Result<Arc<Runs>, IpcError> {
        self.with(|current| Ok(current.runs.clone()))
    }

    pub fn list(&self, workspace: &Workspace) -> Result<Vec<AgentInfo>, IpcError> {
        let (agents, turns) = workspace.with(|session| -> Result<_, IpcError> {
            let turns = session.active_turns();
            let turns: BTreeMap<_, _> = turns
                .filter_map(|record| match &record.actor {
                    Actor::Agent(id) => Some((id.clone(), record.turn.clone())),
                    _ => None,
                })
                .collect();
            Ok((load(session)?, turns))
        })?;
        let Settings { vaults, keys } = self.settings.get();
        let connected = self.with(|current| {
            let found = vaults.get(&settings::key(&current.access.root));
            Ok(found.map(|found| found.tokens.clone()).unwrap_or_default())
        })?;
        let agents = agents.into_iter().map(|agent| {
            let url = agent.model.as_ref().map(|model| model.provider.url());
            AgentInfo {
                host: url.and_then(host),
                has_key: url.is_some_and(|url| keys.contains(url) || self.keys.is_kept(url)),
                connected: connected.contains_key(&agent.id),
                turn: turns.get(&agent.id).cloned(),
                settings: agent.into(),
            }
        });
        Ok(agents.collect())
    }

    pub fn save(
        &self,
        workspace: &Workspace,
        agent: AgentSettings,
        is_new: bool,
    ) -> Result<(), IpcError> {
        let agent = AgentConfig::from(agent);
        let (id, runs_here) = (agent.id.clone(), agent.model.is_some());
        workspace.with(|session| -> Result<_, IpcError> {
            let mut agents = load(session)?;
            match agents.iter_mut().find(|other| other.id == agent.id) {
                Some(_) if is_new => {
                    return Err(other(format!("There is already an agent called {id}.")));
                }
                Some(found) => *found = agent,
                None if is_new => agents.push(agent),
                None => return Err(other(format!("There is no agent called {id}."))),
            }
            Ok(save(session, &agents)?)
        })?;
        if runs_here {
            // Nothing else may act as it.
            self.disconnect(&id)?;
        }
        (self.on_change)();
        Ok(())
    }

    pub fn remove(&self, workspace: &Workspace, id: &str) -> Result<(), IpcError> {
        self.runs()?.stop_agent(id)?;
        workspace.with(|session| -> Result<_, IpcError> {
            let mut agents = load(session)?;
            agents.retain(|agent| agent.id != id);
            Ok(save(session, &agents)?)
        })?;
        self.disconnect(id)?;
        (self.on_change)();
        Ok(())
    }

    /// Lets another program connect as an agent.
    pub fn connect(&self, workspace: &Workspace, id: &str) -> Result<ConnectionInfo, IpcError> {
        let agent = find(workspace, id)?;
        if agent.model.is_some() {
            return Err(other("NOMOJI runs this agent itself."));
        }
        let info = self.with(|current| {
            let root = settings::key(&current.access.root);
            let new = random().map_err(other)?;
            let mut token = String::new();
            self.settings
                .update(|settings| {
                    let tokens = &mut settings.vaults.entry(root.clone()).or_default().tokens;
                    token = tokens.entry(id.to_owned()).or_insert(new).clone();
                })
                .map_err(other)?;
            self.serve(current).map_err(other)?;
            let port = current.server.as_ref().map_or(0, Server::port);
            let program = program().map_err(other)?;
            let args = ["mcp", "--vault", &plain(&root), "--agent", id].map(str::to_owned).to_vec();
            Ok(ConnectionInfo {
                url: format!("http://127.0.0.1:{port}/mcp"),
                token,
                command: program.to_string_lossy().into_owned(),
                args,
            })
        })?;
        (self.on_change)();
        Ok(info)
    }

    /// Keeps other programs from connecting as an agent.
    pub fn disconnect(&self, id: &str) -> Result<(), IpcError> {
        self.with(|current| {
            let root = settings::key(&current.access.root);
            self.settings
                .update(|settings| {
                    if let Some(found) = settings.vaults.get_mut(&root) {
                        found.tokens.remove(id);
                    }
                })
                .map_err(other)?;
            self.serve(current).map_err(other)
        })?;
        (self.on_change)();
        Ok(())
    }

    /// Returns whether the key outlives the app.
    pub fn save_key(&self, workspace: &Workspace, id: &str, key: &str) -> Result<bool, IpcError> {
        let url = url(&find(workspace, id)?)?;
        let key = key.trim();
        if key.is_empty() || !key.chars().all(|c| c.is_ascii_graphic()) {
            return Err(other("That is not a key."));
        }
        let saved = self.keys.set(&url, key);
        self.settings
            .update(|settings| {
                if saved {
                    settings.keys.insert(url);
                }
            })
            .map_err(other)?;
        (self.on_change)();
        Ok(saved)
    }

    pub fn remove_key(&self, workspace: &Workspace, id: &str) -> Result<(), IpcError> {
        let url = url(&find(workspace, id)?)?;
        self.keys.remove(&url).map_err(other)?;
        self.settings
            .update(|settings| {
                settings.keys.remove(&url);
            })
            .map_err(other)?;
        (self.on_change)();
        Ok(())
    }

    pub fn run(&self, workspace: &Workspace, id: &str, intent: &str) -> Result<u32, IpcError> {
        let agent = find(workspace, id)?;
        let url = url(&agent)?;
        let known = self.settings.get().keys.contains(&url) || self.keys.is_kept(&url);
        let key = match known {
            true => self.keys.get(&url).map_err(other)?,
            false => None,
        };
        let needs_key = agent
            .model
            .as_ref()
            .is_some_and(|model| !matches!(model.provider, Provider::Compatible { .. }));
        if needs_key && key.is_none() {
            return Err(other("This agent needs a key. Add one in its settings."));
        }
        let run = self.runs()?.start(&agent, intent, key)?;
        Ok(run.try_into().unwrap_or(u32::MAX))
    }

    /// Stops whatever an agent is doing, wherever it runs.
    pub fn stop(&self, id: &str) -> Result<(), IpcError> {
        Ok(self.runs()?.stop_agent(id)?)
    }

    /// Uses a tool as an agent.
    pub fn call(&self, agent: &str, tool: &str, arguments: &Value) -> Result<Value, IpcError> {
        let toolbox = self.with(|current| Ok(current.toolbox.clone()))?;
        toolbox.call(agent, tool, arguments).map_err(other)
    }

    pub fn list_runs(&self) -> Result<Vec<RunInfo>, IpcError> {
        Ok(self.runs()?.list().into_iter().map(Into::into).collect())
    }
}

fn find(workspace: &Workspace, id: &str) -> Result<AgentConfig, IpcError> {
    let agents = workspace.with(|session| load(session))?;
    let found = agents.into_iter().find(|agent| agent.id == id);
    found.ok_or_else(|| other(format!("There is no agent called {id}.")))
}

fn url(agent: &AgentConfig) -> Result<String, IpcError> {
    let model = agent.model.as_ref().ok_or_else(|| other("NOMOJI does not run this agent."))?;
    Ok(model.provider.url().to_owned())
}

fn random() -> Result<String, getrandom::Error> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes)?;
    Ok(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Where other programs can find this one.
fn program() -> io::Result<PathBuf> {
    let var = |name| std::env::var_os(name).map(PathBuf::from);
    Ok(lasting(std::env::current_exe()?, var("APPDIR"), var("APPIMAGE")))
}

/// An AppImage runs `program` from `mount`, a folder that is there only until it quits. The file
/// `image` stays. Both may instead be those of an AppImage that started this program.
fn lasting(program: PathBuf, mount: Option<PathBuf>, image: Option<PathBuf>) -> PathBuf {
    match (mount, image) {
        (Some(mount), Some(image)) if program.starts_with(&mount) => image,
        _ => program,
    }
}

/// Passes MCP between standard input and output and the app, for `mcp --vault … --agent …`.
pub fn relay(
    args: &[String],
    folder: &Path,
    input: impl io::BufRead,
    output: impl io::Write,
) -> Result<(), String> {
    let usage = "Usage: mcp --vault <path> --agent <id>";
    let [a, vault, b, agent] = args else { return Err(usage.to_owned()) };
    if a != "--vault" || b != "--agent" {
        return Err(usage.to_owned());
    }
    let root = Path::new(vault).canonicalize().unwrap_or_else(|_| vault.into());
    let file = settings::path(folder);
    let find = || {
        let vaults = settings::read(&file).vaults;
        let found =
            vaults.get(&settings::key(&root)).ok_or("No agents can connect to this vault")?;
        let token = found.tokens.get(agent).ok_or("This agent can no longer connect")?;
        Ok((found.port, token.clone()))
    };
    nomoji_agents::relay(input, output, find).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use nomoji_bindings::{ModelSettings, ProviderSettings};
    use serde_json::json;

    use super::*;
    use crate::workspace::Events;

    #[test]
    fn programs_are_told_where_this_one_stays() {
        let path = |text: &str| Some(PathBuf::from(text));
        let mounted = PathBuf::from("/tmp/.mount_a/usr/bin/app");
        let image = || path("/home/me/App.AppImage");
        assert_eq!(lasting(mounted.clone(), path("/tmp/.mount_a"), image()), image().unwrap());
        // Started by another AppImage.
        assert_eq!(lasting(mounted.clone(), path("/tmp/.mount_b"), image()), mounted);
        assert_eq!(lasting(mounted.clone(), None, None), mounted);
    }

    fn tools() -> Arc<Tools> {
        Arc::new(Tools::new(|_| {}))
    }

    fn workspace() -> Workspace {
        let events = Events {
            changed: Box::new(|_| {}),
            failed: Box::new(|_| {}),
            progress: Box::new(|_| {}),
            indexed: Box::new(|| {}),
            history: Box::new(|| {}),
        };
        Workspace::new(|_| Ok(()), 100, || None, events)
    }

    fn agent(id: &str) -> AgentSettings {
        AgentSettings {
            write: vec!["**".into()],
            ..AgentConfig {
                id: id.into(),
                name: id.into(),
                permissions: nomoji_agents::Permissions::default(),
                model: None,
            }
            .into()
        }
    }

    /// What `mcp` says when it is asked to list notes.
    fn notes(folder: &Path, vault: &Path, id: &str) -> Value {
        let args = ["--vault", vault.to_str().unwrap(), "--agent", id].map(str::to_owned);
        let call = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "list_notes", "arguments": {} },
        });
        let mut output = Vec::new();
        relay(&args, folder, format!("{call}\n").as_bytes(), &mut output).unwrap();
        let reply: Value = serde_json::from_slice(&output).unwrap();
        match reply["result"]["content"][0]["text"].as_str() {
            Some(text) => serde_json::from_str(text).unwrap(),
            None => reply["error"]["message"].clone(),
        }
    }

    #[test]
    fn other_programs_can_connect_while_the_vault_is_open() {
        let (config, vault, second) = (
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
            tempfile::tempdir().unwrap(),
        );
        fs::write(vault.path().join("a.md"), "").unwrap();
        fs::write(second.path().join("b.md"), "").unwrap();
        let (workspace, agents) =
            (workspace(), Agents::new(Some(config.path().into()), false, tools(), || {}));
        let list = |id: &str| notes(config.path(), vault.path(), id);
        workspace.open(vault.path(), true).unwrap();
        agents.follow(&workspace);
        agents.save(&workspace, agent("x"), true).unwrap();
        assert!(agents.save(&workspace, agent("x"), true).is_err());
        assert!(agents.save(&workspace, agent("y"), false).is_err());
        assert!(list("x").is_string());

        let first = agents.connect(&workspace, "x").unwrap();
        assert_eq!(agents.connect(&workspace, "x").unwrap(), first);
        assert_eq!(list("x")["notes"], json!(["a.md"]));
        assert!(list("y").is_string());
        assert!(agents.list(&workspace).unwrap()[0].connected);
        let kept = fs::read_to_string(vault.path().join(".nomoji/agents.json")).unwrap();
        assert!(!kept.contains(&first.token));

        // Only while this vault is open.
        workspace.open(second.path(), true).unwrap();
        assert!(list("x").is_string() || list("x")["error"] == "noVault");
        agents.follow(&workspace);
        assert!(list("x").is_string());
        workspace.open(vault.path(), true).unwrap();
        agents.follow(&workspace);
        assert_eq!(list("x")["notes"], json!(["a.md"]));

        agents.disconnect("x").unwrap();
        assert!(list("x").is_string());
        let again = agents.connect(&workspace, "x").unwrap();
        assert_ne!(again.token, first.token);

        // One that NOMOJI runs cannot be anyone else.
        let model = ModelSettings {
            provider: ProviderSettings::Anthropic,
            name: "m".into(),
            instructions: String::new(),
        };
        agents.save(&workspace, AgentSettings { model: Some(model), ..agent("x") }, false).unwrap();
        assert!(list("x").is_string() && agents.connect(&workspace, "x").is_err());

        agents.remove(&workspace, "x").unwrap();
        assert!(agents.list(&workspace).unwrap().is_empty());
        workspace.close();
        agents.follow(&workspace);
        assert!(agents.list_runs().is_err());
    }

    #[test]
    fn a_key_is_only_for_the_address_it_was_given_for() {
        let vault = tempfile::tempdir().unwrap();
        let (workspace, agents) = (workspace(), Agents::new(None, false, tools(), || {}));
        workspace.open(vault.path(), true).unwrap();
        agents.follow(&workspace);
        let with = |url: &str| AgentSettings {
            model: Some(ModelSettings {
                provider: ProviderSettings::Compatible { url: url.into() },
                name: "m".into(),
                instructions: String::new(),
            }),
            ..agent("x")
        };
        agents.save(&workspace, with("http://localhost:1/v1"), true).unwrap();
        assert!(agents.save_key(&workspace, "x", "has space").is_err());
        assert!(!agents.save_key(&workspace, "x", "secret\n").unwrap());
        let has_key = || agents.list(&workspace).unwrap()[0].has_key;
        assert!(has_key());
        // Such as by someone who shares the vault.
        agents.save(&workspace, with("https://example.com/v1"), false).unwrap();
        assert!(!has_key());
        agents.save(&workspace, with("http://localhost:1/v1/"), false).unwrap();
        assert!(has_key());
        agents.remove_key(&workspace, "x").unwrap();
        assert!(!has_key());
        assert!(!format!("{:?}", agents.list(&workspace)).contains("secret"));
    }
}
