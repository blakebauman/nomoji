//! Types that cross the IPC boundary. `web/ipc` is generated from them.

use std::io;

use nomoji_index::{IndexError, MovePlan};
use nomoji_turn::{Note, SessionError};
use nomoji_vault::{Entry, EntryKind, VaultError, VaultPathError};
use serde::Serialize;
use specta::Type;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

impl AppInfo {
    pub fn current() -> Self {
        Self { name: "NOMOJI".to_owned(), version: env!("CARGO_PKG_VERSION").to_owned() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct VaultInfo {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct EntryInfo {
    pub path: String,
    pub folder: bool,
}

impl From<Entry> for EntryInfo {
    fn from(entry: Entry) -> Self {
        Self { path: entry.path.to_string(), folder: entry.kind == EntryKind::Folder }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct NoteContent {
    pub content: String,
    /// Identifies this content when saving over it.
    pub hash: String,
}

impl From<Note> for NoteContent {
    fn from(note: Note) -> Self {
        Self { content: note.content, hash: note.hash.to_string() }
    }
}

/// Text that could not be saved to its note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Draft {
    pub path: String,
    pub content: String,
}

/// Part of a line of text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Part {
    pub text: String,
    /// Whether this part is what matched.
    pub matched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Excerpt {
    /// Counted from 0.
    pub line: u32,
    pub parts: Vec<Part>,
}

/// The lines of a note that matched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Mentions {
    pub path: String,
    pub excerpts: Vec<Excerpt>,
}

impl From<nomoji_index::Mentions> for Mentions {
    fn from(mentions: nomoji_index::Mentions) -> Self {
        let part = |part: nomoji_index::Part| Part { text: part.text, matched: part.matched };
        let excerpt = |excerpt: nomoji_index::Excerpt| Excerpt {
            line: count(excerpt.line),
            parts: excerpt.parts.into_iter().map(part).collect(),
        };
        let excerpts = mentions.excerpts.into_iter().map(excerpt).collect();
        Self { path: mentions.path.to_string(), excerpts }
    }
}

fn all(mentions: Vec<nomoji_index::Mentions>) -> Vec<Mentions> {
    mentions.into_iter().map(Into::into).collect()
}

fn count(number: usize) -> u32 {
    number.try_into().unwrap_or(u32::MAX)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SearchResults {
    /// How many notes match. `notes` may hold fewer.
    pub total: u32,
    /// Best first.
    pub notes: Vec<Mentions>,
}

impl From<nomoji_index::SearchResults> for SearchResults {
    fn from(results: nomoji_index::SearchResults) -> Self {
        Self { total: count(results.total), notes: all(results.notes) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Backlinks {
    /// How many notes link to it. `linked` may hold fewer.
    pub linked_notes: u32,
    pub linked: Vec<Mentions>,
    /// Notes that use its name without a link.
    pub unlinked: Vec<Mentions>,
}

impl From<nomoji_index::Backlinks> for Backlinks {
    fn from(found: nomoji_index::Backlinks) -> Self {
        Self {
            linked_notes: count(found.linked_notes),
            linked: all(found.linked),
            unlinked: all(found.unlinked),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct TagInfo {
    /// Without the `#`.
    pub name: String,
    /// How many notes have it.
    pub count: u32,
}

impl From<(String, usize)> for TagInfo {
    fn from((name, notes): (String, usize)) -> Self {
        Self { name, count: count(notes) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LinkDestination {
    pub path: String,
    /// Counted from 0. `null` unless the link names part of the note.
    pub line: Option<u32>,
}

impl From<nomoji_index::Destination> for LinkDestination {
    fn from(found: nomoji_index::Destination) -> Self {
        Self { path: found.path.to_string(), line: found.line.map(count) }
    }
}

/// The links that a move would break.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LinksToUpdate {
    pub links: u32,
    /// How many notes they are in.
    pub notes: u32,
}

impl From<MovePlan> for LinksToUpdate {
    fn from(plan: MovePlan) -> Self {
        Self { links: count(plan.links), notes: count(plan.edits.len()) }
    }
}

/// Why a command failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct IpcError {
    pub kind: IpcErrorKind,
    /// For people to read.
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum IpcErrorKind {
    /// The file changed on disk since it was read.
    Stale,
    Exists,
    NotFound,
    /// Another actor is editing the note.
    LeaseHeld,
    NotText,
    InvalidPath,
    NoVault,
    /// Another NOMOJI process has the vault open.
    AlreadyOpen,
    /// The folder has so many files that the user should confirm opening it.
    LargeFolder,
    Cancelled,
    Other,
}

impl IpcError {
    pub fn no_vault() -> Self {
        Self { kind: IpcErrorKind::NoVault, message: "no vault is open".to_owned() }
    }

    pub fn large_folder() -> Self {
        Self {
            kind: IpcErrorKind::LargeFolder,
            message: "this folder has a lot of files".to_owned(),
        }
    }

    pub fn cancelled() -> Self {
        Self { kind: IpcErrorKind::Cancelled, message: "cancelled".to_owned() }
    }

    /// A vault is already being opened.
    pub fn opening() -> Self {
        let message = "a vault is already being opened".to_owned();
        Self { kind: IpcErrorKind::Other, message }
    }

    pub fn other(error: &impl ToString) -> Self {
        Self { kind: IpcErrorKind::Other, message: error.to_string() }
    }

    pub fn invalid(error: &impl ToString) -> Self {
        Self { kind: IpcErrorKind::InvalidPath, message: error.to_string() }
    }
}

impl From<VaultPathError> for IpcError {
    fn from(error: VaultPathError) -> Self {
        Self::invalid(&error)
    }
}

impl From<SessionError> for IpcError {
    fn from(error: SessionError) -> Self {
        let kind = match &error {
            SessionError::Vault(VaultError::Stale(_) | VaultError::Raced { .. }) => {
                IpcErrorKind::Stale
            }
            SessionError::Vault(VaultError::Exists(_)) => IpcErrorKind::Exists,
            SessionError::Vault(VaultError::Io(error))
                if error.kind() == io::ErrorKind::NotFound =>
            {
                IpcErrorKind::NotFound
            }
            SessionError::Vault(VaultError::Cancelled) => IpcErrorKind::Cancelled,
            SessionError::LeaseHeld { .. } => IpcErrorKind::LeaseHeld,
            SessionError::NotText(_) => IpcErrorKind::NotText,
            SessionError::AlreadyOpen => IpcErrorKind::AlreadyOpen,
            _ => IpcErrorKind::Other,
        };
        Self { kind, message: error.to_string() }
    }
}

impl From<IndexError> for IpcError {
    fn from(error: IndexError) -> Self {
        match error {
            IndexError::Vault(error) => error.into(),
            error @ IndexError::Search(_) => Self::other(&error),
        }
    }
}

impl From<VaultError> for IpcError {
    fn from(error: VaultError) -> Self {
        SessionError::from(error).into()
    }
}

#[cfg(test)]
mod tests {
    use nomoji_vault::VaultPath;

    use super::*;

    #[test]
    fn reports_the_workspace_version() {
        let info = AppInfo::current();
        assert_eq!((info.name.as_str(), info.version.as_str()), ("NOMOJI", "0.0.0"));
    }

    #[test]
    fn errors_keep_their_kind_and_message() {
        let path = VaultPath::new("a.md").unwrap();
        let error = IpcError::from(VaultError::Stale(path));
        assert_eq!(error.kind, IpcErrorKind::Stale);
        assert_eq!(error.message, "a.md changed on disk");
        let missing = VaultError::Io(io::ErrorKind::NotFound.into());
        assert_eq!(IpcError::from(missing).kind, IpcErrorKind::NotFound);
    }
}
