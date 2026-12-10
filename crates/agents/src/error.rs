use nomoji_turn::{Glob, Refusal, SessionError, VaultError, VaultPath};
use thiserror::Error;

use crate::ConfigError;

/// Why a tool did nothing, for the agent that called it.
#[derive(Debug, Error)]
pub enum ToolError {
    #[error("no vault is open")]
    NoVault,
    #[error("this agent has been removed from the vault")]
    NoSuchAgent,
    #[error("there is no tool called {0}")]
    NoSuchTool(String),
    #[error("bad arguments: {0}")]
    BadArguments(String),
    #[error("{0} is outside what this agent may read")]
    NotReadable(VaultPath),
    #[error("{0} is outside what this agent may change")]
    NotWritable(String),
    #[error("there is no note called {0}")]
    NoSuchNote(VaultPath),
    #[error("this needs a turn: call request_turn first")]
    NoTurn,
    #[error(
        "you already have a turn, or are waiting for one: to start again, call abandon_turn first"
    )]
    HasTurn,
    #[error("you have nothing waiting as {0}")]
    NoSuchRequest(u64),
    #[error("this text is not in the note: {0:?}")]
    TextNotFound(String),
    #[error("this text is in the note more than once, so include more of what is around it: {0:?}")]
    TextNotUnique(String),
    #[error("no link in {from} can lead to {to}")]
    CannotLink { from: VaultPath, to: VaultPath },
    #[error("the plugin failed: {0}")]
    Plugin(String),
    #[error("searching failed: {0}")]
    Index(String),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Session(#[from] SessionError),
}

impl ToolError {
    /// A name for the kind of error, which does not change.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::NoVault => "noVault",
            Self::NoSuchAgent => "noSuchAgent",
            Self::NoSuchTool(_) => "noSuchTool",
            Self::BadArguments(_) => "badArguments",
            Self::NotReadable(_) | Self::NotWritable(_) => "outOfScope",
            Self::NoSuchNote(_) => "noSuchNote",
            Self::NoTurn => "noTurn",
            Self::HasTurn => "hasTurn",
            Self::NoSuchRequest(_) => "noSuchRequest",
            Self::TextNotFound(_) => "textNotFound",
            Self::TextNotUnique(_) => "textNotUnique",
            Self::CannotLink { .. } => "cannotLink",
            Self::Plugin(_) => "pluginFailed",
            Self::Index(_) | Self::Config(_) => "other",
            Self::Session(error) => match error {
                SessionError::LeaseHeld { .. } => "leaseHeld",
                SessionError::NotText(_) => "notText",
                SessionError::NoSuchTurn(_) => "noSuchTurn",
                SessionError::Vault(VaultError::Stale(_)) => "stale",
                SessionError::Vault(VaultError::Exists(_)) => "exists",
                SessionError::Refused(refusal) => match refusal {
                    Refusal::BadScope(_) => "badArguments",
                    Refusal::ScopeBusy { .. } => "scopeBusy",
                    Refusal::NotActive(_) => "noTurn",
                    Refusal::OutOfScope(_) => "outOfScope",
                    Refusal::OverBudget(_) => "overBudget",
                    Refusal::ChangedByOther(_) => "changedByOther",
                    Refusal::NameUsed(_) => "nameUsed",
                    Refusal::MemoRequired => "memoRequired",
                    Refusal::NotNote(_) => "notNote",
                    Refusal::NoSuchNote(_) => "noSuchNote",
                    Refusal::TooManyWaiting => "tooManyWaiting",
                    Refusal::NotWaiting(_) => "noSuchRequest",
                    Refusal::Denied(_) => "denied",
                    Refusal::NotAgent => "other",
                },
                _ => "other",
            },
        }
    }

    pub(crate) fn not_writable(glob: &Glob) -> Self {
        Self::NotWritable(glob.to_string())
    }
}

impl From<Refusal> for ToolError {
    fn from(refusal: Refusal) -> Self {
        Self::Session(refusal.into())
    }
}

impl From<VaultError> for ToolError {
    fn from(error: VaultError) -> Self {
        Self::Session(error.into())
    }
}
