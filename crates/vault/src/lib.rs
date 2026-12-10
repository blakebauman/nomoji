//! Vault scanning, watching, path normalization and atomic file access.

mod files;
mod path;
mod watch;

pub use files::{ContentHash, Entry, EntryKind, Scan, Vault, VaultError};
pub use path::{VaultPath, VaultPathError};
pub use watch::{WatchEvent, Watcher};
