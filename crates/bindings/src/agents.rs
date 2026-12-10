use nomoji_agents::{
    AgentConfig, Approve, ConfigError, Limits, Permissions, Run, RunError, RunState, Step,
    ToolError,
};
use nomoji_turn::{Approval, Wants};
use serde::{Deserialize, Serialize};
use specta::Type;

use crate::{ActorInfo, FileChange, IpcError};

/// An agent, as it is kept in the vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct AgentSettings {
    pub id: String,
    pub name: String,
    /// Globs.
    pub read: Vec<String>,
    pub write: Vec<String>,
    pub approve: ApproveSettings,
    pub limits: LimitSettings,
    /// Whether it may use the tools that plugins add.
    #[serde(rename = "pluginTools")]
    pub plugin_tools: bool,
    /// What NOMOJI runs it on. `null` if it is another program that connects over MCP.
    pub model: Option<ModelSettings>,
}

/// What needs the user's approval.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ApproveSettings {
    pub turns: bool,
    pub deletes: bool,
    pub moves: bool,
    pub overwrites: bool,
}

/// The most that one turn may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct LimitSettings {
    pub files: u32,
    pub bytes: u32,
    pub minutes: u32,
    pub tokens: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
pub struct ModelSettings {
    pub provider: ProviderSettings,
    pub name: String,
    pub instructions: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProviderSettings {
    Anthropic,
    #[serde(rename = "openai")]
    OpenAi,
    Compatible {
        url: String,
    },
}

impl From<AgentConfig> for AgentSettings {
    fn from(agent: AgentConfig) -> Self {
        let AgentConfig { id, name, permissions, model } = agent;
        let Permissions { read, write, approve, limits, plugin_tools } = permissions;
        let Approve { turns, deletes, moves, overwrites } = approve;
        let Limits { files, bytes, minutes, tokens } = limits;
        Self {
            id,
            name,
            read,
            write,
            approve: ApproveSettings { turns, deletes, moves, overwrites },
            limits: LimitSettings { files, bytes, minutes, tokens },
            plugin_tools,
            model: model.map(|model| ModelSettings {
                provider: match model.provider {
                    nomoji_agents::Provider::Anthropic => ProviderSettings::Anthropic,
                    nomoji_agents::Provider::OpenAi => ProviderSettings::OpenAi,
                    nomoji_agents::Provider::Compatible { url } => {
                        ProviderSettings::Compatible { url }
                    }
                },
                name: model.name,
                instructions: model.instructions,
            }),
        }
    }
}

impl From<AgentSettings> for AgentConfig {
    fn from(agent: AgentSettings) -> Self {
        let AgentSettings { id, name, read, write, approve, limits, plugin_tools, model } = agent;
        let ApproveSettings { turns, deletes, moves, overwrites } = approve;
        let LimitSettings { files, bytes, minutes, tokens } = limits;
        Self {
            id,
            name,
            permissions: Permissions {
                read,
                write,
                approve: Approve { turns, deletes, moves, overwrites },
                limits: Limits { files, bytes, minutes, tokens },
                plugin_tools,
            },
            model: model.map(|model| nomoji_agents::Model {
                provider: match model.provider {
                    ProviderSettings::Anthropic => nomoji_agents::Provider::Anthropic,
                    ProviderSettings::OpenAi => nomoji_agents::Provider::OpenAi,
                    ProviderSettings::Compatible { url } => {
                        nomoji_agents::Provider::Compatible { url }
                    }
                },
                name: model.name,
                instructions: model.instructions,
            }),
        }
    }
}

/// An agent, and what this computer keeps for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct AgentInfo {
    pub settings: AgentSettings,
    /// The host that NOMOJI sends notes to for it, if it has a model.
    pub host: Option<String>,
    /// Whether there is a key for that.
    pub has_key: bool,
    /// Whether another program can connect as it.
    pub connected: bool,
    /// The turn it has.
    pub turn: Option<String>,
}

/// What another program needs to connect as an agent. It is as good as a password.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct ConnectionInfo {
    pub url: String,
    pub token: String,
    /// What to run instead, for programs that use standard input and output.
    pub command: String,
    pub args: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RunInfo {
    pub id: u32,
    /// The agent's id.
    pub agent: String,
    pub intent: String,
    pub status: RunStatus,
    /// Why it failed.
    pub error: Option<String>,
    /// The turn it has or had.
    pub turn: Option<String>,
    pub tokens: u32,
    /// Oldest first.
    pub steps: Vec<RunStep>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum RunStatus {
    Running,
    Done,
    Stopped,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RunStep {
    Said {
        text: String,
    },
    Tool {
        name: String,
        /// The note or whatever else it is for.
        about: Option<String>,
        /// Why it failed.
        error: Option<String>,
    },
    /// It sent something over the network.
    Network {
        /// As RFC 3339.
        at: String,
        host: String,
    },
}

impl From<Run> for RunInfo {
    fn from(run: Run) -> Self {
        let (status, error) = match run.state {
            RunState::Running => (RunStatus::Running, None),
            RunState::Done => (RunStatus::Done, None),
            RunState::Stopped => (RunStatus::Stopped, None),
            RunState::Failed(why) => (RunStatus::Failed, Some(why)),
        };
        let steps = run.steps.into_iter().map(|step| match step {
            Step::Said(text) => RunStep::Said { text },
            Step::Tool { name, about, error } => RunStep::Tool { name, about, error },
            Step::Network { at, host } => RunStep::Network { at: at.to_string(), host },
        });
        Self {
            id: run.id.try_into().unwrap_or(u32::MAX),
            agent: run.agent,
            intent: run.intent,
            status,
            error,
            turn: run.turn,
            tokens: run.tokens.try_into().unwrap_or(u32::MAX),
            steps: steps.collect(),
        }
    }
}

/// Something that the user has yet to decide.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct ApprovalInfo {
    pub ticket: u32,
    pub actor: ActorInfo,
    pub wants: ApprovalWants,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ApprovalWants {
    Turn { scope: Vec<String>, intent: String },
    Change { turn: String, change: FileChange },
}

impl From<Approval> for ApprovalInfo {
    fn from(approval: Approval) -> Self {
        Self {
            // Counted from 1 each time a vault is opened.
            ticket: approval.ticket.try_into().unwrap_or(u32::MAX),
            actor: approval.actor.into(),
            wants: match approval.wants {
                Wants::Turn { scope, intent } => ApprovalWants::Turn { scope, intent },
                Wants::Change { turn, change } => {
                    ApprovalWants::Change { turn, change: change.into() }
                }
            },
        }
    }
}

impl From<ToolError> for IpcError {
    fn from(error: ToolError) -> Self {
        match error {
            ToolError::Session(error) => error.into(),
            ToolError::NoVault => Self::no_vault(),
            error => Self::other(&error),
        }
    }
}

impl From<ConfigError> for IpcError {
    fn from(error: ConfigError) -> Self {
        Self::other(&error)
    }
}

impl From<RunError> for IpcError {
    fn from(error: RunError) -> Self {
        Self::other(&error)
    }
}
