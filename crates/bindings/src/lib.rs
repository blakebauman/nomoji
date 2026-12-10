//! Types that cross the IPC boundary. `web/ipc` is generated from them.

use std::io;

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
