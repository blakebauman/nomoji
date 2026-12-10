use nomoji_turn::TurnRecord;
use serde::Serialize;
use specta::Type;

use crate::{ActorInfo, count};

/// Every note, and how they link.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct GraphInfo {
    pub notes: Vec<GraphNote>,
    /// What links lead to that does not exist.
    pub missing: Vec<String>,
    /// Which are linked, in either direction. A number past the notes is one of `missing`.
    pub links: Vec<(u32, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct GraphNote {
    pub path: String,
    pub tags: Vec<String>,
}

impl From<nomoji_index::Graph> for GraphInfo {
    fn from(graph: nomoji_index::Graph) -> Self {
        let note =
            |(path, tags): (nomoji_vault::VaultPath, _)| GraphNote { path: path.to_string(), tags };
        Self {
            notes: graph.notes.into_iter().map(note).collect(),
            missing: graph.missing,
            links: graph.links.into_iter().map(|(a, b)| (count(a), count(b))).collect(),
        }
    }
}

/// The last time an agent changed a note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct TouchInfo {
    pub path: String,
    pub actor: ActorInfo,
    pub at: String,
}

impl From<(String, TurnRecord)> for TouchInfo {
    fn from((path, turn): (String, TurnRecord)) -> Self {
        Self { path, actor: turn.actor.into(), at: turn.completed.unwrap_or(turn.started) }
    }
}
