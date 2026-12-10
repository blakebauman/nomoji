//! Actors, scopes, turns and the governor. Every vault write goes through this crate.
// The one crate allowed to: docs/decisions/0002-vault-write-boundary.md.
#![allow(clippy::disallowed_methods)]

mod actor;
mod base;
mod governor;
mod history;
mod memo;
mod merge;
mod record;
mod revert;
mod review;
mod scope;
mod session;
mod state;

pub use nomoji_vault::{ContentHash, VaultError, VaultPath};

pub use actor::{Actor, ParseActorError};
pub use governor::{
    AgentWrite, Approval, Budget, Gates, Grant, Limit, Refusal, TurnRequest, Wants, Wrote,
};
pub use history::History;
pub use memo::{Memo, Next};
pub use merge::Chunk;
pub use record::{Change, FORMAT, FileVersion, Op, RecordError, TurnRecord};
pub use revert::{Conflict, Resolution, RevertFile, RevertPlan, RevertStep};
pub use review::Highlight;
pub use scope::Glob;
pub use session::{Edit, IDLE_TIMEOUT, Note, PluginFiles, Progress, Session, SessionError, Trash};
pub use state::{InvalidTransition, TurnState};
