//! The MCP server, agent tools, provider clients and agent loop.

mod config;
mod edit;
mod error;
mod server;
mod stdio;
mod toolbox;
mod tools;

pub use config::{AgentConfig, Approve, ConfigError, Limits, Permissions, load, save};
pub use error::ToolError;
pub use server::Server;
pub use stdio::{StdioError, relay};
pub use toolbox::{Host, Toolbox};
pub use tools::{INSTRUCTIONS, Tool, tools};
