//! The last known state of every file, used to notice when another program changes one.
//!
//! Everything here is a cache in `.nomoji/cache/`. Losing it loses only the ability to describe
//! outside edits made before it is rebuilt.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use nomoji_vault::{ContentHash, EntryKind, Vault, VaultError, VaultPath};
use serde::{Deserialize, Serialize};

use crate::record::FileVersion;
use crate::{Change, SessionError};

const MANIFEST: &str = "cache/base.json";

/// Larger files are tracked by hash, without a copy of their content.
const MAX_COPY: usize = 4 * 1024 * 1024;

const TIME_PRECISION: Duration = Duration::from_secs(2);

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Base {
    files: BTreeMap<String, Known>,
    /// The newest turn. Keeps ids in order across restarts if the clock goes back.
    #[serde(default)]
    pub last_turn: Option<String>,
    /// Content read by the last `detect`, for `accept`.
    #[serde(skip)]
    pending: HashMap<String, Vec<u8>>,
    /// Whether `files` has been filled from the vault at least once.
    #[serde(skip)]
    ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Known {
    #[serde(flatten)]
    version: FileVersion,
    /// When the file last changed, in nanoseconds since 1970. `None` means the content must be read
    /// to check it.
    changed: Option<u64>,
}

impl Base {
    pub fn load(vault: &Vault) -> Result<Self, SessionError> {
        let saved = vault.read_state(MANIFEST)?;
        let saved = saved.and_then(|json| serde_json::from_slice::<Self>(&json).ok());
        Ok(match saved {
            Some(base) => Self { ready: true, ..base },
            None => Self::default(),
        })
    }

    pub fn save(&self, vault: &Vault) -> Result<(), SessionError> {
        Ok(vault.write_state(MANIFEST, &serde_json::to_vec(self)?)?)
    }

    pub fn matches(&self, path: &VaultPath, hash: ContentHash) -> bool {
        self.files.get(path.as_str()).is_some_and(|known| known.version.sha256 == hash.to_string())
    }

    /// Whether there is evidence that `change` was written: the base includes it, or holds a copy
    /// of its content, which is made only after a write.
    pub fn accepted(&self, vault: &Vault, change: &Change) -> bool {
        let Some(after) = &change.after else { return false };
        self.files.get(&change.path).is_some_and(|known| known.version == *after)
            || self.content(vault, &after.sha256).is_some()
    }

    /// Accepts `change` without reading the disk.
    pub fn assume(&mut self, change: &Change) {
        if let Some(version) = change.after.clone() {
            self.files.insert(change.path.clone(), Known { version, changed: None });
        }
    }

    /// Accepts `bytes` as a file's content.
    pub fn put(&mut self, vault: &Vault, path: &VaultPath, bytes: &[u8]) {
        let version = FileVersion::of(bytes);
        if bytes.len() <= MAX_COPY && std::str::from_utf8(bytes).is_ok() {
            // Without the copy, the next outside edit simply has no diff.
            let _ = vault.write_cache(&copy_name(&version.sha256), bytes);
        }
        let known = Known { version, changed: None };
        if let Some(old) = self.files.insert(path.to_string(), known) {
            self.drop_copy(vault, &old.version.sha256);
        }
    }

    pub fn rename(&mut self, from: &VaultPath, to: &VaultPath) {
        if let Some(known) = self.files.remove(from.as_str()) {
            self.files.insert(to.to_string(), known);
        }
    }

    /// The change that deleting a file would make.
    pub fn deletion(&self, vault: &Vault, path: &VaultPath) -> Option<Change> {
        let known = self.files.get(path.as_str())?;
        let content = self.content(vault, &known.version.sha256);
        Some(Change::deleted(path, (known.version.clone(), content.as_deref())))
    }

    pub fn remove(&mut self, vault: &Vault, path: &VaultPath) {
        if let Some(old) = self.files.remove(path.as_str()) {
            self.drop_copy(vault, &old.version.sha256);
        }
    }

    /// Compares the vault with the last known state, without accepting the differences. The first
    /// time, there is nothing to compare with and this accepts everything.
    pub fn detect(&mut self, vault: &Vault) -> Result<Vec<Change>, SessionError> {
        self.pending.clear();
        let started = SystemTime::now();
        let scan = vault.scan()?;
        let mut seen = HashSet::new();
        let mut changes = Vec::new();
        let mut created = Vec::new();
        for entry in scan.entries.into_iter().filter(|entry| entry.kind == EntryKind::File) {
            let key = entry.path.to_string();
            seen.insert(key.clone());
            let known = self.files.get(&key);
            // Some filesystems round times to as much as two seconds, so a file that changed more
            // recently than that could change again without showing it.
            let settled = |time: &SystemTime| {
                started.duration_since(*time).is_ok_and(|age| age > TIME_PRECISION)
            };
            let changed = entry.changed.filter(settled).and_then(nanos);
            if known.is_some_and(|known| {
                changed.is_some() && known.changed == changed && known.version.bytes == entry.bytes
            }) {
                continue;
            }
            let bytes = match vault.read(&entry.path) {
                Ok(bytes) => bytes,
                // Deleted or locked since the scan. The next sync sees it again.
                Err(VaultError::Io(_)) => continue,
                Err(error) => return Err(error.into()),
            };
            let version = FileVersion::of(&bytes);
            match known {
                Some(known) if known.version == version => {
                    // A write during the read would leave a different size or time behind, so
                    // this can only skip content that was read.
                    self.files.insert(key, Known { version, changed });
                    continue;
                }
                Some(known) => {
                    let content = self.content(vault, &known.version.sha256);
                    let before = (known.version.clone(), content.as_deref());
                    changes.push(Change::modified_from(&entry.path, before, &bytes));
                }
                None if !self.ready => {
                    self.put(vault, &entry.path, &bytes);
                    self.files.insert(key, Known { version, changed });
                    continue;
                }
                None => created.push((entry.path, version)),
            }
            self.pending.insert(key, bytes);
        }
        if !self.ready {
            self.ready = true;
            self.save(vault)?;
            return Ok(Vec::new());
        }

        for (key, known) in &self.files {
            let Ok(path) = VaultPath::new(key) else { continue };
            // A folder that cannot be read says nothing about its files.
            let location = vault.root().join(key);
            if seen.contains(key) || scan.skipped.iter().any(|skip| location.starts_with(skip)) {
                continue;
            }
            // A file that vanished while an identical one appeared was moved.
            match created.iter().position(|(_, version)| *version == known.version) {
                Some(index) => {
                    let (to, version) = created.swap_remove(index);
                    changes.push(Change::renamed(&path, &to, version));
                }
                None => {
                    let content = self.content(vault, &known.version.sha256);
                    let before = (known.version.clone(), content.as_deref());
                    changes.push(Change::deleted(&path, before));
                }
            }
        }
        for (path, _) in created {
            if let Some(bytes) = self.pending.get(path.as_str()) {
                changes.push(Change::created(&path, bytes));
            }
        }
        Ok(changes)
    }

    /// Accepts the changes the last `detect` found.
    pub fn accept(&mut self, vault: &Vault, changes: &[Change]) {
        let mut pending = std::mem::take(&mut self.pending);
        for change in changes {
            let gone = change.from.as_ref().or(change.after.is_none().then_some(&change.path));
            if let Some(old) = gone.and_then(|gone| self.files.remove(gone)) {
                self.drop_copy(vault, &old.version.sha256);
            }
            if let (Some(bytes), Ok(path)) =
                (pending.remove(&change.path), VaultPath::new(&change.path))
            {
                self.put(vault, &path, &bytes);
            }
        }
    }

    /// The last known content, if there is an undamaged copy.
    fn content(&self, vault: &Vault, sha256: &str) -> Option<Vec<u8>> {
        let bytes = vault.read_state(&copy_name(sha256)).ok()??;
        (ContentHash::of(&bytes).to_string() == sha256).then_some(bytes)
    }

    fn drop_copy(&self, vault: &Vault, sha256: &str) {
        if !self.files.values().any(|known| known.version.sha256 == sha256) {
            // A leftover copy only wastes space.
            let _ = vault.remove_state(&copy_name(sha256));
        }
    }
}

fn copy_name(sha256: &str) -> String {
    format!("cache/base/{sha256}")
}

fn nanos(time: SystemTime) -> Option<u64> {
    time.duration_since(UNIX_EPOCH).ok()?.as_nanos().try_into().ok()
}
