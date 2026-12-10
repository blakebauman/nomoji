//! What happened in the vault, and the earlier versions of its files.

use std::collections::BTreeMap;
use std::panic::resume_unwind;
use std::thread;

use nomoji_vault::{ContentHash, Vault, VaultError, VaultPath};

use crate::record::EXTENSION;
use crate::{Actor, Change, Op, Session, SessionError, TurnRecord};

/// Larger files are not kept, so changes to them cannot be reverted.
const MAX_KEPT: usize = 4 * 1024 * 1024;

/// How many files to write at once. Tests stop between batches, as a crash would.
pub(crate) const BATCH: usize = if cfg!(test) { 1 } else { 64 };

/// How many threads read the history. They mostly wait for the disk.
const READERS: usize = 8;

/// Every turn by id, without diffs.
pub struct History(BTreeMap<String, TurnRecord>);

impl History {
    /// Reads the history of a vault. This can take seconds, so [`Session::set_history`] lets it
    /// happen while the vault is in use.
    pub fn read(vault: &Vault) -> Result<Self, SessionError> {
        let mut names = vault.list_state("turns")?;
        names.retain(|name| name.ends_with(EXTENSION));
        let read = &|names: &[String]| -> Result<Vec<TurnRecord>, VaultError> {
            let mut records = Vec::new();
            for name in names {
                let Some(json) = vault.read_state(name)? else { continue };
                // One that is damaged, or from a newer version, must not hide the rest.
                records.extend(TurnRecord::parse(&json).ok().map(without_diffs));
            }
            Ok(records)
        };
        let mut turns = BTreeMap::new();
        thread::scope(|scope| {
            let part = names.len().div_ceil(READERS).max(1);
            let readers: Vec<_> =
                names.chunks(part).map(|names| scope.spawn(move || read(names))).collect();
            for reader in readers {
                let records = match reader.join() {
                    Ok(records) => records?,
                    Err(panic) => resume_unwind(panic),
                };
                turns.extend(records.into_iter().map(|record| (record.turn.clone(), record)));
            }
            Ok(Self(turns))
        })
    }
}

impl Session {
    /// Provides the history, so that nothing needs to wait while it is read.
    pub fn set_history(&mut self, History(mut turns): History) {
        // What happened since it was read, or while it was.
        for (turn, record) in std::mem::take(&mut self.recent) {
            match record {
                Some(record) => drop(turns.insert(turn, record)),
                None => drop(turns.remove(&turn)),
            }
        }
        self.history = Some(turns);
    }

    /// Every turn by id, which is oldest first. They have no diffs: [`Self::turn`] does.
    pub fn turns(&mut self) -> Result<&BTreeMap<String, TurnRecord>, SessionError> {
        if self.history.is_none() {
            let history = History::read(&self.vault)?;
            self.set_history(history);
        }
        Ok(self.history.get_or_insert_default())
    }

    /// A turn, with its diffs.
    pub fn turn(&self, id: &str) -> Result<TurnRecord, SessionError> {
        // An id that is not a ULID could name any file.
        let valid = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric());
        let missing = || SessionError::NoSuchTurn(id.to_owned());
        if !valid {
            return Err(missing());
        }
        let json = self.vault.read_state(&TurnRecord::file_name_of(id))?.ok_or_else(missing)?;
        Ok(TurnRecord::parse(&json)?)
    }

    /// The turns that changed the file now at `path`, newest first, following it through moves.
    /// If there is no such file, those of the last one that was there.
    pub fn turns_of(&mut self, path: &VaultPath) -> Result<Vec<TurnRecord>, SessionError> {
        let mut name = path.to_string();
        let mut found = Vec::new();
        for turn in self.turns()?.values().rev() {
            let Some(change) = turn.changes.iter().find(|change| change.path == name) else {
                continue;
            };
            found.push(turn.clone());
            // Reverting a deletion creates the same file again.
            if change.op == Op::Created && turn.reverts.is_none() {
                break;
            }
            if let Some(from) = &change.from {
                name.clone_from(from);
            }
        }
        Ok(found)
    }

    /// The agents' last turn on each file that is still there, by where it is now. Those that were
    /// reverted don't count.
    pub fn agent_touches(&mut self) -> Result<BTreeMap<String, TurnRecord>, SessionError> {
        let mut found: BTreeMap<String, Vec<&TurnRecord>> = BTreeMap::new();
        for turn in self.turns()?.values() {
            for change in &turn.changes {
                if let Some(from) = &change.from
                    && let Some(touches) = found.remove(from)
                {
                    found.insert(change.path.clone(), touches);
                }
                if let Some(reverted) = &turn.reverts
                    && let Some(touches) = found.get_mut(&change.path)
                {
                    touches.retain(|touch| touch.turn != *reverted);
                }
                if change.op == Op::Deleted {
                    found.remove(&change.path);
                } else if matches!(turn.actor, Actor::Agent(_)) {
                    found.entry(change.path.clone()).or_default().push(turn);
                }
            }
        }
        let last =
            |(path, touches): (String, Vec<&TurnRecord>)| Some((path, (*touches.last()?).clone()));
        Ok(found.into_iter().filter_map(last).collect())
    }

    /// Where the file that `change` left is now, according to the turns after `turn`.
    pub(crate) fn locate(
        &mut self,
        turn: &str,
        change: &Change,
    ) -> Result<Option<VaultPath>, SessionError> {
        let mut name = change.path.clone();
        // The turn that deleted it, if it is gone.
        let mut deleted_by: Option<&str> = None;
        self.turns()?;
        let turns = self.history.take().unwrap_or_default();
        for later in turns.values().filter(|later| later.turn.as_str() > turn) {
            if deleted_by.is_some() {
                // Reverting that turn creates the same file again.
                let restored = later.reverts.as_deref() == deleted_by
                    && later.changes.iter().any(|c| c.op == Op::Created && c.path == name);
                if restored {
                    deleted_by = None;
                }
                continue;
            }
            for change in &later.changes {
                if change.from.as_ref() == Some(&name) {
                    name.clone_from(&change.path);
                    break;
                }
                if change.op == Op::Deleted && change.path == name {
                    deleted_by = Some(&later.turn);
                    break;
                }
            }
        }
        let gone = deleted_by.is_some();
        self.history = Some(turns);
        if gone {
            return Ok(None);
        }
        Ok(VaultPath::new(&name).ok().filter(|path| self.vault.find(path).is_some()))
    }

    /// Changes whenever the history or the reviews do.
    pub fn history_version(&self) -> u64 {
        self.history_version
    }

    pub(crate) fn remember(&mut self, record: &TurnRecord) {
        self.history_version += 1;
        let (turn, record) = (record.turn.clone(), without_diffs(record.clone()));
        match &mut self.history {
            Some(turns) => drop(turns.insert(turn, record)),
            None => drop(self.recent.insert(turn, Some(record))),
        }
    }

    pub(crate) fn forget(&mut self, turn: &str) {
        self.history_version += 1;
        match &mut self.history {
            Some(turns) => drop(turns.remove(turn)),
            None => drop(self.recent.insert(turn.to_owned(), None)),
        }
    }

    /// Keeps a version of a file that is about to change, so that the change can be reverted.
    pub(crate) fn keep(&self, bytes: &[u8]) -> Result<(), SessionError> {
        let name = kept_name(&ContentHash::of(bytes).to_string());
        if bytes.len() <= MAX_KEPT && self.vault.read_state(&name)?.as_deref() != Some(bytes) {
            self.vault.write_state(&name, bytes)?;
        }
        Ok(())
    }

    /// As `keep`, for many versions.
    pub(crate) fn keep_all(
        &self,
        versions: impl Iterator<Item = Result<Vec<u8>, VaultError>>,
    ) -> Result<(), SessionError> {
        let mut pending = Vec::new();
        let mut size = 0;
        for bytes in versions {
            let bytes = bytes?;
            let name = kept_name(&ContentHash::of(&bytes).to_string());
            if bytes.len() > MAX_KEPT || self.vault.read_state(&name)?.as_ref() == Some(&bytes) {
                continue;
            }
            size += bytes.len();
            pending.push((name, bytes));
            if pending.len() >= BATCH || size > 4 * MAX_KEPT {
                self.vault.write_state_all(&pending)?;
                pending.clear();
                size = 0;
            }
        }
        Ok(self.vault.write_state_all(&pending)?)
    }

    /// Keeps what another program's changes replaced, if it is known.
    pub(crate) fn keep_outside(&self, changes: &[Change]) {
        for before in
            changes.iter().filter(|c| c.before != c.after).filter_map(|c| c.before.as_ref())
        {
            if let Some(bytes) = self.base.content(&self.vault, &before.sha256)
                && bytes.len() <= MAX_KEPT
            {
                // There may be thousands, so this does not wait for the disk. Without the copy,
                // the change cannot be reverted.
                let _ = self.vault.write_cache(&kept_name(&before.sha256), &bytes);
            }
        }
    }

    /// Earlier content, if it was kept.
    pub(crate) fn kept(&self, sha256: &str) -> Option<Vec<u8>> {
        let kept = self.vault.read_state(&kept_name(sha256)).ok().flatten();
        kept.filter(|bytes| ContentHash::of(bytes).to_string() == sha256)
            .or_else(|| self.base.content(&self.vault, sha256))
    }
}

fn kept_name(sha256: &str) -> String {
    format!("history/{sha256}")
}

fn without_diffs(mut record: TurnRecord) -> TurnRecord {
    record.changes.iter_mut().for_each(|change| change.diff = None);
    record
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn turns_taken_while_the_history_is_read_are_in_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut session = Session::open(dir.path()).unwrap();
        let [a, b, c] = ["a.md", "b.md", "c.md"].map(|name| VaultPath::new(name).unwrap());
        session.create_note(&a, "").unwrap();
        let history = History::read(session.vault()).unwrap();
        session.create_note(&b, "").unwrap();
        let note = session.open_note(&a).unwrap();
        session.save_note(&a, "x", note.hash).unwrap();
        session.set_history(history);
        session.create_note(&c, "").unwrap();
        let on_disk = History::read(session.vault()).unwrap().0;
        assert_eq!(on_disk.len(), 4);
        assert_eq!(*session.turns().unwrap(), on_disk);
    }
}
