//! Vault scanning, watching, path normalization and atomic file access.

mod files;
mod path;
mod watch;

pub use files::{ContentHash, Entry, EntryKind, FileWrite, Scan, Vault, VaultError, move_to_trash};
pub use path::{VaultPath, VaultPathError};
pub use watch::{WatchEvent, Watcher};
