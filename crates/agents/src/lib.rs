//! The MCP server, agent tools, provider clients and agent loop.

mod config;
mod edit;
mod error;
mod provider;
mod run;
mod server;
mod stdio;
mod toolbox;
mod tools;

pub use config::{
    AgentConfig, Approve, ConfigError, Limits, Model, Permissions, Provider, load, save,
};
pub use error::ToolError;
pub use provider::host;
pub use run::{Run, RunError, RunState, Runs, Step};
pub use server::Server;
pub use stdio::{StdioError, relay};
pub use toolbox::{Host, PluginTools, Toolbox};
pub use tools::{INSTRUCTIONS, Tool, tools};
