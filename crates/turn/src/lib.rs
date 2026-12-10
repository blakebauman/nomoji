//! Actors, scopes, turns and the governor. Every vault write goes through this crate.
// The one crate allowed to: docs/decisions/0002-vault-write-boundary.md.
#![allow(clippy::disallowed_methods)]

mod actor;
mod base;
mod record;
mod session;
mod state;

pub use actor::{Actor, ParseActorError};
pub use record::{Change, FORMAT, FileVersion, Op, RecordError, TurnRecord};
pub use session::{Edit, IDLE_TIMEOUT, Note, Progress, Session, SessionError, Trash};
pub use state::{InvalidTransition, TurnState};
