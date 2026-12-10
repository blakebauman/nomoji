//! Which agents may use a vault, and how. Kept in `.nomoji/agents.json`, without any secrets.

use jiff::SignedDuration;
use nomoji_turn::{Budget, Gates, Glob, Refusal, Session, SessionError};
use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::provider;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentConfig {
    /// Lowercase letters, digits and hyphens. It names the agent in the history, so it never
    /// changes.
    pub id: String,
    pub name: String,
    pub permissions: Permissions,
    /// What NOMOJI runs it on. Without one, it is another program that connects over MCP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<Model>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub provider: Provider,
    /// What the provider calls it.
    pub name: String,
    /// What to tell it besides how to use the tools.
    #[serde(default)]
    pub instructions: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Provider {
    Anthropic,
    #[serde(rename = "openai")]
    OpenAi,
    /// Anything with OpenAI's chat completions, such as a model on this computer.
    Compatible {
        /// Such as `http://localhost:11434/v1`.
        url: String,
    },
}

impl Provider {
    /// Where it is. A key is kept for each of these, and only ever sent there.
    pub fn url(&self) -> &str {
        match self {
            Self::Anthropic => "https://api.anthropic.com/v1",
            Self::OpenAi => "https://api.openai.com/v1",
            Self::Compatible { url } => url.trim_end_matches('/'),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Permissions {
    /// Globs. An agent may also read whatever it may write.
    pub read: Vec<String>,
    pub write: Vec<String>,
    pub approve: Approve,
    pub limits: Limits,
    /// Whether it may use the tools that plugins add.
    pub plugin_tools: bool,
}

impl Default for Permissions {
    fn default() -> Self {
        Self {
            read: vec!["**".to_owned()],
            write: Vec::new(),
            approve: Approve::default(),
            limits: Limits::default(),
            plugin_tools: false,
        }
    }
}

/// What needs the user's approval. See [`Gates`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Approve {
    pub turns: bool,
    pub deletes: bool,
    pub moves: bool,
    pub overwrites: bool,
}

impl Default for Approve {
    fn default() -> Self {
        let Gates { turns, deletes, moves, overwrites } = Gates::default();
        Self { turns, deletes, moves, overwrites }
    }
}

/// The most that one turn may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Limits {
    pub files: u32,
    pub bytes: u32,
    pub minutes: u32,
    /// Counts only agents that NOMOJI runs.
    pub tokens: u32,
}

impl Default for Limits {
    fn default() -> Self {
        Self { files: 20, bytes: 500_000, minutes: 30, tokens: 500_000 }
    }
}

impl Permissions {
    pub(crate) fn reads(&self) -> Result<Vec<Glob>, Refusal> {
        self.read.iter().chain(&self.write).map(|glob| Glob::new(glob)).collect()
    }

    pub(crate) fn writes(&self) -> Result<Vec<Glob>, Refusal> {
        self.write.iter().map(|glob| Glob::new(glob)).collect()
    }

    pub(crate) fn gates(&self) -> Gates {
        let Approve { turns, deletes, moves, overwrites } = self.approve;
        Gates { turns, deletes, moves, overwrites }
    }

    pub(crate) fn budget(&self) -> Budget {
        let Limits { files, bytes, minutes, tokens } = self.limits;
        Budget {
            files: files as usize,
            bytes: bytes.into(),
            time: SignedDuration::from_mins(minutes.into()),
            tokens: Some(tokens.into()),
        }
    }
}

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("could not read .nomoji/agents.json: {0}")]
    Unreadable(#[from] serde_json::Error),
    #[error("an agent's id can have only lowercase letters, digits and hyphens: {0:?}")]
    BadId(String),
    #[error("two agents have the id {0}")]
    SameId(String),
    #[error("an agent needs a name")]
    NoName,
    #[error("say which model the agent uses")]
    NoModel,
    #[error("not the address of a model: {0:?}")]
    BadUrl(String),
    #[error(transparent)]
    BadScope(#[from] Refusal),
    #[error(transparent)]
    Session(#[from] SessionError),
}

/// The agents of a vault. Fails as a whole if anything is wrong: guessing what was meant could
/// allow too much.
pub fn load(session: &Session) -> Result<Vec<AgentConfig>, ConfigError> {
    let Some(json) = session.agents()? else { return Ok(Vec::new()) };
    let agents: Vec<AgentConfig> = serde_json::from_slice(&json)?;
    check(&agents)?;
    Ok(agents)
}

pub fn save(session: &mut Session, agents: &[AgentConfig]) -> Result<(), ConfigError> {
    check(agents)?;
    let mut json = serde_json::to_vec_pretty(agents)?;
    json.push(b'\n');
    Ok(session.save_agents(&json)?)
}

fn check(agents: &[AgentConfig]) -> Result<(), ConfigError> {
    for (index, agent) in agents.iter().enumerate() {
        let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        if agent.id.is_empty() || agent.id.len() > 64 || !agent.id.chars().all(allowed) {
            return Err(ConfigError::BadId(agent.id.clone()));
        }
        if agents[..index].iter().any(|other| other.id == agent.id) {
            return Err(ConfigError::SameId(agent.id.clone()));
        }
        if agent.name.trim().is_empty() {
            return Err(ConfigError::NoName);
        }
        agent.permissions.reads()?;
        if let Some(model) = &agent.model {
            if model.name.trim().is_empty() {
                return Err(ConfigError::NoModel);
            }
            let url = model.provider.url();
            if provider::host(url).is_none() {
                return Err(ConfigError::BadUrl(url.to_owned()));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agents_are_saved_and_checked() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::open(dir.path()).unwrap();
        assert_eq!(load(&session).unwrap(), []);
        let agent = AgentConfig {
            id: "researcher".into(),
            name: "Researcher".into(),
            permissions: Permissions { write: vec!["Notes/**".into()], ..Permissions::default() },
            model: None,
        };
        save(&mut session, std::slice::from_ref(&agent)).unwrap();
        assert_eq!(load(&session).unwrap(), std::slice::from_ref(&agent));

        assert!(save(&mut session, &[agent.clone(), agent.clone()]).is_err());
        for id in ["", "A", "a b", "../x"] {
            let agent = AgentConfig { id: id.into(), ..agent.clone() };
            assert!(save(&mut session, &[agent]).is_err(), "{id}");
        }
        let on = |url: &str| AgentConfig {
            model: Some(Model {
                provider: Provider::Compatible { url: url.into() },
                name: "small".into(),
                instructions: String::new(),
            }),
            ..agent.clone()
        };
        save(&mut session, &[on("http://localhost:11434/v1/")]).unwrap();
        for url in ["", "localhost", "file:///etc/passwd", "http://user@host/v1", "http://a/v1?b"] {
            assert!(save(&mut session, &[on(url)]).is_err(), "{url}");
        }
        let bad = Permissions { write: vec!["../**".into()], ..Permissions::default() };
        let bad = AgentConfig { permissions: bad, ..agent.clone() };
        assert!(save(&mut session, &[bad]).is_err());

        // What is left out is as strict as it gets.
        session.save_agents(br#"[{"id":"a","name":"A","permissions":{}}]"#).unwrap();
        let [agent] = &load(&session).unwrap()[..] else { panic!() };
        assert_eq!(agent.permissions, Permissions::default());
        assert!(agent.permissions.approve.deletes && agent.permissions.write.is_empty());
        session.save_agents(b"[{").unwrap();
        assert!(load(&session).is_err());
    }
}
