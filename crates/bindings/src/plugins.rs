use serde::{Deserialize, Serialize};
use specta::Type;

/// A plugin in the vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct PluginInfo {
    /// The name of its folder.
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    /// Identifies what its files hold.
    pub hash: String,
    pub state: PluginState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PluginState {
    Off,
    On {
        /// The address of its module.
        url: String,
    },
    /// It is not what the user allowed any more.
    Changed,
    Broken {
        /// Why it cannot be used.
        message: String,
    },
}

/// A tool that a plugin offers to agents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct PluginToolInfo {
    /// As agents call it: `<plugin>__<tool>`.
    pub name: String,
    pub description: String,
    /// A JSON Schema for the arguments, as JSON.
    pub arguments: String,
    pub read_only: bool,
}

/// One change to a note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PluginWrite {
    Create {
        path: String,
        content: String,
    },
    Edit {
        path: String,
        /// The hash of what the note must hold.
        expected: String,
        content: String,
    },
    /// Updates links to it too.
    Move {
        from: String,
        to: String,
    },
    Delete {
        path: String,
    },
}
