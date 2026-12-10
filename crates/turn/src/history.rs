//! What happened in the vault, and the earlier versions of its files.

use std::collections::BTreeMap;

use nomoji_vault::{ContentHash, VaultPath};

use crate::record::EXTENSION;
use crate::{Change, Op, Session, SessionError, TurnRecord};

/// Larger files are not kept, so changes to them cannot be reverted.
const MAX_KEPT: usize = 4 * 1024 * 1024;

impl Session {
    /// Every turn by id, which is oldest first. They have no diffs: [`Self::turn`] does.
    pub fn turns(&mut self) -> Result<&BTreeMap<String, TurnRecord>, SessionError> {
        let turns = match self.history.take() {
            Some(turns) => turns,
            None => self.read_turns()?,
        };
        Ok(self.history.insert(turns))
    }

    fn read_turns(&self) -> Result<BTreeMap<String, TurnRecord>, SessionError> {
        let mut turns = BTreeMap::new();
        for name in self.vault.list_state("turns")? {
            if !name.ends_with(EXTENSION) {
                continue;
            }
            let Some(json) = self.vault.read_state(&name)? else { continue };
            // One that is damaged, or from a newer version, must not hide the rest.
            if let Ok(record) = TurnRecord::parse(&json) {
                turns.insert(record.turn.clone(), without_diffs(record));
            }
        }
        Ok(turns)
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

    /// Where the file that `change` left is now, according to the turns after `turn`.
    pub(crate) fn locate(
        &mut self,
        turn: &str,
        change: &Change,
    ) -> Result<Option<VaultPath>, SessionError> {
        let mut name = change.path.clone();
        // The turn that deleted it, if it is gone.
        let mut deleted_by: Option<&str> = None;
        let turns = match self.history.take() {
            Some(turns) => turns,
            None => self.read_turns()?,
        };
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
        if let Some(turns) = &mut self.history {
            turns.insert(record.turn.clone(), without_diffs(record.clone()));
        }
    }

    pub(crate) fn forget(&mut self, turn: &str) {
        self.history_version += 1;
        if let Some(turns) = &mut self.history {
            turns.remove(turn);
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
