use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::File;
use std::io;
use std::path::Path;

use jiff::{SignedDuration, ZonedDateTime};
use nomoji_vault::{ContentHash, EntryKind, FileWrite, Vault, VaultError, VaultPath};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use ulid::Ulid;

use crate::base::Base;
use crate::governor::Governor;
use crate::history::BATCH;
use crate::record::{FileVersion, RecordError, format_time};
use crate::review::Reviews;
use crate::{Actor, Change, InvalidTransition, Refusal, TurnRecord, TurnState};

/// How long after the last edit a human turn ends.
pub const IDLE_TIMEOUT: SignedDuration = SignedDuration::from_mins(2);

#[derive(Debug, Error)]
pub enum SessionError {
    #[error("this vault is already open in another NOMOJI window")]
    AlreadyOpen,
    #[error("{path} is being edited by {holder}")]
    LeaseHeld { path: VaultPath, holder: Actor },
    #[error("{0} is not open for editing")]
    NotOpen(VaultPath),
    #[error("{0} is not a text file")]
    NotText(VaultPath),
    #[error("could not write the change record")]
    Record(#[from] serde_json::Error),
    #[error("there is no turn {0}")]
    NoSuchTurn(String),
    #[error("this turn has not finished, or has already been reverted")]
    NotRevertible(String),
    #[error("{0} has changed since, so you need to choose what it should hold")]
    Unresolved(VaultPath),
    #[error("could not read the change record")]
    Unreadable(#[from] RecordError),
    #[error("could not read the unsaved changes in .nomoji/{DRAFTS}")]
    Drafts(#[source] serde_json::Error),
    #[error("could not read what has been reviewed in .nomoji/reviews.json")]
    Reviews(#[source] serde_json::Error),
    #[error(transparent)]
    Refused(#[from] Refusal),
    #[error(transparent)]
    Transition(#[from] InvalidTransition),
    #[error(transparent)]
    Vault(#[from] VaultError),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub content: String,
    /// Pass this to [`Session::save_note`].
    pub hash: ContentHash,
}

/// How far opening a vault has got.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress {
    /// Files checked, or entries found while there is no total.
    pub done: usize,
    pub total: Option<usize>,
}

/// How to delete a file or folder.
pub type Trash = fn(&Path) -> io::Result<()>;

type Clock = Box<dyn Fn() -> ZonedDateTime + Send>;

/// An open vault: the only way to change its files.
pub struct Session {
    pub(crate) vault: Vault,
    pub(crate) human: Actor,
    pub(crate) clock: Clock,
    pub(crate) governor: Governor,
    pub(crate) leases: HashMap<String, Actor>,
    editing: Option<HumanTurn>,
    pub(crate) base: Base,
    /// Outside changes not yet returned by `sync`.
    unreported: BTreeSet<VaultPath>,
    /// Every change not yet returned by `take_changed`.
    pub(crate) changed: BTreeSet<VaultPath>,
    pub(crate) trash: Trash,
    /// Every turn, without diffs, once something has asked for them.
    pub(crate) history: Option<BTreeMap<String, TurnRecord>>,
    /// Turns stored, or removed, while there is no `history`.
    pub(crate) recent: BTreeMap<String, Option<TurnRecord>>,
    pub(crate) reviews: Option<Reviews>,
    /// Goes up whenever the history or the reviews change.
    pub(crate) history_version: u64,
    _lock: File,
    #[cfg(test)]
    pub(crate) writes_before_crash: Option<usize>,
}

/// New text for a note.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub path: VaultPath,
    /// What the note must hold.
    pub expected: ContentHash,
    pub content: String,
}

/// The turn being written, saved before it changes any file. If NOMOJI stops part-way, the next
/// open uses this to work out which changes happened.
#[derive(Serialize, Deserialize)]
struct Journal {
    record: TurnRecord,
    /// The record before its latest change.
    previous: Option<TurnRecord>,
}

const AGENTS: &str = "agents.json";
const SETTINGS: &str = "settings.json";
/// How the window was arranged.
const LAYOUT: &str = "workspace.json";
/// The user's CSS files.
const SNIPPETS: &str = "snippets";
const PLUGINS: &str = "plugins";
const PLUGIN_DATA: &str = "plugin-data";
const MAX_PLUGIN_BYTES: usize = 20 * 1024 * 1024;
const MAX_PLUGIN_FILES: usize = 500;

/// A plugin's files, by their path in its folder.
pub type PluginFiles = BTreeMap<String, Vec<u8>>;

const DRAFTS: &str = "drafts.json";
const JOURNAL: &str = "journal.json";
/// What an agent is doing at this moment. Its turn can be open at the same time as the human's.
const AGENT_JOURNAL: &str = "agent-journal.json";

#[derive(Serialize, Deserialize)]
struct Step {
    /// The agent's turn with the step, and without.
    with: TurnRecord,
    without: TurnRecord,
    change: Change,
}

/// A human's turn on one note.
struct HumanTurn {
    path: VaultPath,
    record: TurnRecord,
    /// The note's content when the turn started.
    original: Vec<u8>,
    last_edit: ZonedDateTime,
}

impl Session {
    pub fn open(root: &Path) -> Result<Self, SessionError> {
        Self::open_with_trash(root, nomoji_vault::move_to_trash)
    }

    /// Opens a vault whose deleted files go somewhere other than the system trash.
    pub fn open_with_trash(root: &Path, trash: Trash) -> Result<Self, SessionError> {
        Self::with_clock(root, trash, Box::new(ZonedDateTime::now))
    }

    /// Like [`Self::open_with_trash`], calling `on_progress` regularly. Fails with
    /// [`VaultError::Cancelled`] once it returns false.
    pub fn open_with_progress(
        root: &Path,
        trash: Trash,
        on_progress: &mut dyn FnMut(Progress) -> bool,
    ) -> Result<Self, SessionError> {
        Self::start(root, trash, Box::new(ZonedDateTime::now), on_progress)
    }

    /// Whether this folder has been opened as a vault before.
    pub fn has_opened(vault: &Vault) -> Result<bool, SessionError> {
        Base::is_saved(vault)
    }

    fn with_clock(root: &Path, trash: Trash, clock: Clock) -> Result<Self, SessionError> {
        Self::start(root, trash, clock, &mut |_| true)
    }

    fn start(
        root: &Path,
        trash: Trash,
        clock: Clock,
        on_progress: &mut dyn FnMut(Progress) -> bool,
    ) -> Result<Self, SessionError> {
        let vault = Vault::open(root)?;
        let lock = vault.lock()?.ok_or(SessionError::AlreadyOpen)?;
        let base = Base::load(&vault)?;
        let mut session = Self {
            vault,
            human: Actor::Human("local".to_owned()),
            clock,
            leases: HashMap::new(),
            editing: None,
            base,
            unreported: BTreeSet::new(),
            changed: BTreeSet::new(),
            trash,
            history: None,
            recent: BTreeMap::new(),
            reviews: None,
            history_version: 0,
            governor: Governor::default(),
            _lock: lock,
            #[cfg(test)]
            writes_before_crash: None,
        };
        session.recover()?;
        session.recover_step()?;
        session.end_left_over_turns()?;
        session.record_outside_with(on_progress)?;
        // Whoever opened the vault has yet to read it.
        session.unreported.clear();
        session.changed.clear();
        // Keep the file times it learned, so the next open need not read every file.
        session.base.save(&session.vault)?;
        Ok(session)
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    /// Reads a note and takes its write lease for the human.
    pub fn open_note(&mut self, path: &VaultPath) -> Result<Note, SessionError> {
        let bytes = self.vault.read(path)?;
        let hash = ContentHash::of(&bytes);
        if !self.base.matches(path, hash) {
            self.record_outside()?;
        }
        let content = String::from_utf8(bytes).map_err(|_| SessionError::NotText(path.clone()))?;
        self.acquire_lease(path, &self.human.clone())?;
        Ok(Note { content, hash })
    }

    /// Releases the human's lease on a note and ends the turn on it.
    pub fn close_note(&mut self, path: &VaultPath) -> Result<(), SessionError> {
        if self.editing.as_ref().is_some_and(|turn| turn.path == *path) {
            self.end_turn()?;
        }
        self.release_lease(path, &self.human.clone());
        Ok(())
    }

    /// Saves an open note if the disk still holds `expected`. Returns the new hash.
    pub fn save_note(
        &mut self,
        path: &VaultPath,
        content: &str,
        expected: ContentHash,
    ) -> Result<ContentHash, SessionError> {
        if self.lease_holder(path) != Some(&self.human) {
            return Err(SessionError::NotOpen(path.clone()));
        }
        let (after, hash) = (content.as_bytes(), ContentHash::of(content.as_bytes()));
        self.end_idle_turn()?;
        if self.editing.as_ref().is_some_and(|turn| turn.path != *path) {
            self.end_turn()?;
        }
        let before = match self.vault.read(path) {
            Ok(before) if ContentHash::of(&before) == expected => before,
            Ok(_) => return Err(VaultError::Stale(path.clone()).into()),
            Err(VaultError::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                return Err(VaultError::Stale(path.clone()).into());
            }
            Err(error) => return Err(error.into()),
        };
        if hash == expected {
            return Ok(hash);
        }
        // The caller has seen an outside edit that is not recorded yet.
        if !self.base.matches(path, expected) {
            self.record_outside()?;
        }

        let now = (self.clock)();
        let previous = self.editing.as_ref().map(|turn| turn.record.clone());
        let (mut record, original) = match &self.editing {
            Some(turn) => (turn.record.clone(), turn.original.clone()),
            None => {
                self.keep(&before)?;
                (self.start_turn(self.human.clone()), before)
            }
        };
        record.set_change(Change::modified(path, &original, after));
        self.begin(&record, previous.as_ref())?;
        if let Err(error) = self.vault.replace(path, after, expected) {
            // Report the failed save even if this fails too. Opening the vault repairs the record.
            let _ = match previous {
                Some(previous) => self.begin(&previous, None),
                None => self.discard(&record),
            };
            return Err(error.into());
        }
        self.base.put(&self.vault, path, after);
        self.changed.insert(path.clone());
        self.editing = Some(HumanTurn { path: path.clone(), record, original, last_edit: now });
        Ok(hash)
    }

    /// Saves which agents may use the vault, and how.
    pub fn save_agents(&mut self, json: &[u8]) -> Result<(), SessionError> {
        Ok(self.vault.write_state(AGENTS, json)?)
    }

    pub fn agents(&self) -> Result<Option<Vec<u8>>, SessionError> {
        Ok(self.vault.read_state(AGENTS)?)
    }

    pub fn save_settings(&mut self, json: &[u8]) -> Result<(), SessionError> {
        Ok(self.vault.write_state(SETTINGS, json)?)
    }

    pub fn settings(&self) -> Result<Option<Vec<u8>>, SessionError> {
        Ok(self.vault.read_state(SETTINGS)?)
    }

    pub fn save_layout(&mut self, json: &[u8]) -> Result<(), SessionError> {
        Ok(self.vault.write_state(LAYOUT, json)?)
    }

    pub fn layout(&self) -> Result<Option<Vec<u8>>, SessionError> {
        Ok(self.vault.read_state(LAYOUT)?)
    }

    /// The files of each plugin, by its folder's name. `None` if they are too large.
    pub fn plugins(&self) -> Result<BTreeMap<String, Option<PluginFiles>>, SessionError> {
        let mut found: BTreeMap<String, Option<PluginFiles>> = BTreeMap::new();
        let mut sizes: HashMap<String, usize> = HashMap::new();
        for file in self.vault.list_state(PLUGINS)? {
            let Some((id, name)) =
                file.strip_prefix("plugins/").and_then(|name| name.split_once('/'))
            else {
                continue;
            };
            let files = found.entry(id.to_owned()).or_insert_with(|| Some(PluginFiles::new()));
            let Some(read) = files else { continue };
            let bytes = self.vault.read_state(&file)?.unwrap_or_default();
            let size = sizes.entry(id.to_owned()).or_default();
            *size += bytes.len();
            read.insert(name.to_owned(), bytes);
            if *size > MAX_PLUGIN_BYTES || read.len() > MAX_PLUGIN_FILES {
                *files = None;
            }
        }
        Ok(found)
    }

    /// What a plugin has saved. `id` must be one that [`plugins`](Self::plugins) gave.
    pub fn plugin_data(&self, id: &str) -> Result<Option<Vec<u8>>, SessionError> {
        Ok(self.vault.read_state(&format!("{PLUGIN_DATA}/{id}.json"))?)
    }

    pub fn save_plugin_data(&mut self, id: &str, json: &[u8]) -> Result<(), SessionError> {
        Ok(self.vault.write_state(&format!("{PLUGIN_DATA}/{id}.json"), json)?)
    }

    /// The user's CSS files, by name.
    pub fn snippets(&self) -> Result<BTreeMap<String, String>, SessionError> {
        let mut found = BTreeMap::new();
        for file in self.vault.list_state(SNIPPETS)? {
            let Some(name) =
                file.strip_prefix("snippets/").and_then(|name| name.strip_suffix(".css"))
            else {
                continue;
            };
            if let Some(css) = self.vault.read_state(&file)? {
                found.insert(name.to_owned(), String::from_utf8_lossy(&css).into_owned());
            }
        }
        Ok(found)
    }

    /// Keeps text that cannot be saved to its note yet, so that it outlives this process.
    pub fn save_draft(&mut self, path: &VaultPath, content: &str) -> Result<(), SessionError> {
        let mut drafts = self.drafts()?;
        drafts.insert(path.as_str().to_owned(), content.to_owned());
        self.write_drafts(&drafts)
    }

    pub fn remove_draft(&mut self, path: &VaultPath) -> Result<(), SessionError> {
        let mut drafts = self.drafts()?;
        if drafts.remove(path.as_str()).is_none() {
            return Ok(());
        }
        self.write_drafts(&drafts)
    }

    /// Text kept by [`Self::save_draft`], by path.
    pub fn drafts(&self) -> Result<BTreeMap<String, String>, SessionError> {
        match self.vault.read_state(DRAFTS)? {
            Some(json) => serde_json::from_slice(&json).map_err(SessionError::Drafts),
            None => Ok(BTreeMap::new()),
        }
    }

    fn write_drafts(&self, drafts: &BTreeMap<String, String>) -> Result<(), SessionError> {
        if drafts.is_empty() {
            return Ok(self.vault.remove_state(DRAFTS)?);
        }
        let json = serde_json::to_vec(drafts).map_err(SessionError::Drafts)?;
        Ok(self.vault.write_state(DRAFTS, &json)?)
    }

    /// Ends the human's turn if they have stopped typing. Call this regularly.
    pub fn end_idle_turn(&mut self) -> Result<(), SessionError> {
        let now = (self.clock)();
        match &self.editing {
            Some(turn) if now.duration_since(&turn.last_edit) >= IDLE_TIMEOUT => self.end_turn(),
            _ => Ok(()),
        }
    }

    /// Ends the human's turn, if there is one.
    pub fn end_turn(&mut self) -> Result<(), SessionError> {
        let Some(turn) = &self.editing else { return Ok(()) };
        let mut record = turn.record.clone();
        // Undoing every edit leaves nothing to record.
        if record.changes.iter().all(|change| change.before == change.after) {
            self.discard(&record)?;
        } else {
            self.complete(&mut record)?;
        }
        self.editing = None;
        Ok(())
    }

    /// Creates a note, as a turn of its own.
    pub fn create_note(&mut self, path: &VaultPath, content: &str) -> Result<(), SessionError> {
        self.record_outside()?;
        let bytes = content.as_bytes();
        self.single_turn(vec![Change::created(path, bytes)], |vault, base| {
            vault.create(path, bytes)?;
            base.put(vault, path, bytes);
            Ok(())
        })?;
        self.changed.insert(path.clone());
        Ok(())
    }

    /// Creates a folder. Folders are not files, so this is not a turn.
    pub fn create_folder(&mut self, path: &VaultPath) -> Result<(), SessionError> {
        Ok(self.vault.create_folder(path)?)
    }

    /// Moves a note or a folder and makes `edits` to other notes or the ones moved, all in a turn
    /// of its own. The human's leases move with it. Returns the notes that another program changed
    /// at the last moment, which were not edited.
    pub fn move_entry(
        &mut self,
        from: &VaultPath,
        to: &VaultPath,
        edits: &[Edit],
    ) -> Result<Vec<VaultPath>, SessionError> {
        self.record_outside()?;
        self.end_turn()?;
        let moved = |path: &VaultPath| {
            // Both halves are valid paths, so the result is too.
            within(from, path).and_then(|rest| VaultPath::new(&format!("{to}{rest}")).ok())
        };
        let mut moves = Vec::new();
        for source in self.writable_files(from)? {
            if let Some(target) = moved(&source) {
                moves.push((source, target));
            }
        }
        let mut changes = Vec::new();
        for Edit { path, expected, content } in edits {
            self.check_writable(path)?;
            let before = self.vault.read(path)?;
            if ContentHash::of(&before) != *expected {
                return Err(VaultError::Stale(path.clone()).into());
            }
            let change = match moved(path) {
                Some(target) => {
                    Change::renamed_and_modified(path, &target, &before, content.as_bytes())
                }
                None => Change::modified(path, &before, content.as_bytes()),
            };
            changes.push(change);
        }
        self.keep_all(edits.iter().map(|edit| self.vault.read(&edit.path)))?;

        let mut record = self.start_turn(self.human.clone());
        for (source, target) in &moves {
            let version = FileVersion::of(&self.vault.read(source)?);
            record.set_change(Change::renamed(source, target, version));
        }
        // An empty folder has nothing to record.
        if !moves.is_empty() {
            self.before_write();
            self.begin(&record, None)?;
        }
        self.before_write();
        if let Err(error) = self.vault.rename(from, to) {
            // As in `save_note`.
            let _ = self.discard(&record);
            return Err(error.into());
        }
        for (source, target) in &moves {
            self.base.rename(source, target);
            self.move_lease(source, target);
        }
        self.changed.extend(moves.into_iter().flat_map(|(source, target)| [source, target]));

        let mut skipped = Vec::new();
        if !changes.is_empty() {
            let only_moved = record.clone();
            changes.into_iter().for_each(|change| record.set_change(change));
            self.before_write();
            self.begin(&record, Some(&only_moved))?;
            let edits: Vec<_> = edits
                .iter()
                .map(|edit| {
                    let path = moved(&edit.path).unwrap_or_else(|| edit.path.clone());
                    (path, edit.content.as_bytes(), Some(edit.expected))
                })
                .collect();
            for path in self.write_all(&edits) {
                record.changes.retain(|change| change.path != path.as_str());
                let earlier = only_moved.changes.iter().find(|change| change.path == path.as_str());
                record.changes.extend(earlier.cloned());
                skipped.push(path);
            }
        }
        self.before_write();
        if record.changes.is_empty() {
            self.discard(&record)?;
        } else {
            self.complete(&mut record)?;
        }
        Ok(skipped)
    }

    /// Creates files, or replaces ones that hold what is expected. Returns those that failed.
    pub(crate) fn write_all(
        &mut self,
        writes: &[(VaultPath, &[u8], Option<ContentHash>)],
    ) -> Vec<VaultPath> {
        let mut failed = Vec::new();
        for batch in writes.chunks(BATCH) {
            self.before_write();
            let files: Vec<_> = batch
                .iter()
                .map(|(path, bytes, expected)| FileWrite { path, bytes, expected: *expected })
                .collect();
            let results = self.vault.write_all(&files);
            for ((path, bytes, _), result) in batch.iter().zip(results) {
                if result.is_ok() {
                    self.base.put(&self.vault, path, bytes);
                    self.changed.insert(path.clone());
                } else {
                    failed.push(path.clone());
                }
            }
        }
        failed
    }

    /// Where tests stop, as a crash would.
    pub(crate) fn before_write(&mut self) {
        #[cfg(test)]
        if let Some(left) = &mut self.writes_before_crash {
            assert!(*left > 0, "crashed on purpose");
            *left -= 1;
        }
    }

    /// Moves a note or a folder to the trash, as a turn of its own.
    pub fn trash_entry(&mut self, path: &VaultPath) -> Result<(), SessionError> {
        self.record_outside()?;
        // End the turn first, so that the deletion starts from its result.
        self.end_turn()?;
        let files = self.writable_files(path)?;
        // Reading one that is only in cloud storage would download it.
        let here = |file: &&VaultPath| self.vault.find(file).is_some_and(|e| !e.online_only);
        self.keep_all(files.iter().filter(here).map(|file| self.vault.read(file)))?;
        let changes = files.iter().filter_map(|file| self.base.deletion(&self.vault, file));
        let (changes, trash) = (changes.collect(), self.trash);
        self.single_turn(changes, |vault, base| {
            vault.trash(path, trash)?;
            files.iter().for_each(|file| base.remove(vault, file));
            Ok(())
        })?;
        for file in files {
            self.drop_lease(&file);
            self.changed.insert(file);
        }
        Ok(())
    }

    /// The files at or under `path`, if no other actor is editing any of them.
    pub(crate) fn writable_files(&self, path: &VaultPath) -> Result<Vec<VaultPath>, SessionError> {
        let mut files = Vec::new();
        for entry in self.vault.scan()?.entries {
            if entry.kind != EntryKind::File || within(path, &entry.path).is_none() {
                continue;
            }
            self.check_writable(&entry.path)?;
            files.push(entry.path);
        }
        Ok(files)
    }

    /// Fails if another actor is editing `path`.
    pub(crate) fn check_writable(&self, path: &VaultPath) -> Result<(), SessionError> {
        match self.lease_holder(path) {
            Some(holder) if *holder != self.human => {
                Err(SessionError::LeaseHeld { path: path.clone(), holder: holder.clone() })
            }
            _ => Ok(()),
        }
    }

    /// The id of the human's turn, if there is one.
    pub(crate) fn editing_turn(&self) -> Option<&str> {
        self.editing.as_ref().map(|turn| turn.record.turn.as_str())
    }

    /// Takes the lease on a file that has gone from whoever holds it.
    pub(crate) fn drop_lease(&mut self, path: &VaultPath) {
        self.leases.remove(&lease_key(path));
    }

    pub(crate) fn move_lease(&mut self, from: &VaultPath, to: &VaultPath) {
        if let Some(holder) = self.leases.remove(&lease_key(from)) {
            self.leases.insert(lease_key(to), holder);
        }
    }

    pub fn lease_holder(&self, path: &VaultPath) -> Option<&Actor> {
        self.leases.get(&lease_key(path))
    }

    /// Gives `actor` the only right to write `path`, until released.
    pub fn acquire_lease(&mut self, path: &VaultPath, actor: &Actor) -> Result<(), SessionError> {
        match self.lease_holder(path) {
            Some(holder) if holder != actor => {
                Err(SessionError::LeaseHeld { path: path.clone(), holder: holder.clone() })
            }
            _ => {
                self.leases.insert(lease_key(path), actor.clone());
                Ok(())
            }
        }
    }

    /// Does nothing unless `actor` holds the lease.
    pub fn release_lease(&mut self, path: &VaultPath, actor: &Actor) {
        if self.lease_holder(path) == Some(actor) {
            self.leases.remove(&lease_key(path));
        }
    }

    /// Runs `write` as a complete turn. Without changes there is nothing to record.
    fn single_turn(
        &mut self,
        changes: Vec<Change>,
        write: impl FnOnce(&Vault, &mut Base) -> Result<(), VaultError>,
    ) -> Result<(), SessionError> {
        self.end_turn()?;
        if changes.is_empty() {
            return Ok(write(&self.vault, &mut self.base)?);
        }
        let mut record = self.start_turn(self.human.clone());
        changes.into_iter().for_each(|change| record.set_change(change));
        self.begin(&record, None)?;
        if let Err(error) = write(&self.vault, &mut self.base) {
            // As in `save_note`.
            let _ = self.discard(&record);
            return Err(error.into());
        }
        self.complete(&mut record)
    }

    pub(crate) fn start_turn(&mut self, actor: Actor) -> TurnRecord {
        let last = self.base.last_turn.as_deref().and_then(|id| Ulid::from_string(id).ok());
        let record = TurnRecord::start(actor, &(self.clock)(), last);
        self.base.last_turn = Some(record.turn.clone());
        record
    }

    /// Records an intended change. Call this before making it.
    pub(crate) fn begin(
        &mut self,
        record: &TurnRecord,
        previous: Option<&TurnRecord>,
    ) -> Result<(), SessionError> {
        let journal = Journal { record: record.clone(), previous: previous.cloned() };
        self.vault.write_state(JOURNAL, &serde_json::to_vec(&journal)?)?;
        self.store(record)
    }

    pub(crate) fn complete(&mut self, record: &mut TurnRecord) -> Result<(), SessionError> {
        record.state = record.state.transition(TurnState::Completed)?;
        record.completed = Some(format_time(&(self.clock)()));
        self.store(record)?;
        // Without the journal, the base is the only proof that these changes were NOMOJI's.
        self.base.save(&self.vault)?;
        Ok(self.vault.remove_state(JOURNAL)?)
    }

    pub(crate) fn discard(&mut self, record: &TurnRecord) -> Result<(), SessionError> {
        self.vault.remove_state(&record.file_name())?;
        self.forget(&record.turn);
        self.base.save(&self.vault)?;
        Ok(self.vault.remove_state(JOURNAL)?)
    }

    pub(crate) fn store(&mut self, record: &TurnRecord) -> Result<(), SessionError> {
        self.vault.write_state(&record.file_name(), &record.to_json()?)?;
        self.remember(record);
        Ok(())
    }

    /// Records one change that an agent is about to make.
    pub(crate) fn begin_step(
        &mut self,
        with: &TurnRecord,
        without: &TurnRecord,
        change: &Change,
    ) -> Result<(), SessionError> {
        let step = Step { with: with.clone(), without: without.clone(), change: change.clone() };
        self.vault.write_state(AGENT_JOURNAL, &serde_json::to_vec(&step)?)?;
        self.store(with)
    }

    pub(crate) fn end_step(&mut self) -> Result<(), SessionError> {
        self.base.save(&self.vault)?;
        Ok(self.vault.remove_state(AGENT_JOURNAL)?)
    }

    /// As `recover`, for an agent.
    fn recover_step(&mut self) -> Result<(), SessionError> {
        let Some(json) = self.vault.read_state(AGENT_JOURNAL)? else { return Ok(()) };
        if let Ok(Step { with, without, change }) = serde_json::from_slice(&json) {
            self.base.last_turn = self.base.last_turn.take().max(Some(with.turn.clone()));
            let accepted = self.base.accepted(&self.vault, &change);
            if self.settle(&change)? {
                self.store(&with)?;
            } else if accepted {
                self.base.assume(&change);
                self.store(&with)?;
            } else {
                self.store(&without)?;
            }
        }
        self.end_step()
    }

    /// Settles a turn that was interrupted the last time this vault was open.
    fn recover(&mut self) -> Result<(), SessionError> {
        let Some(json) = self.vault.read_state(JOURNAL)? else { return Ok(()) };
        // It is written atomically, so damage means it is not ours to interpret. The sync that
        // follows still records whatever changed.
        let Ok(Journal { mut record, previous }) = serde_json::from_slice(&json) else {
            return Ok(self.vault.remove_state(JOURNAL)?);
        };
        // ULIDs sort by age, and an outside turn may have been recorded since this one began.
        self.base.last_turn = self.base.last_turn.take().max(Some(record.turn.clone()));
        let earlier = previous.map(|previous| previous.changes).unwrap_or_default();
        let mut happened = Vec::new();
        for change in std::mem::take(&mut record.changes) {
            let previous = earlier.iter().find(|other| other.path == change.path);
            if self.settle(&change)? {
                happened.push(change);
            } else if let Some(previous) = previous
                && self.settle(previous)?
            {
                happened.push(previous.clone());
            } else if self.base.accepted(&self.vault, &change) {
                // It was written, and another program has changed the file since.
                self.base.assume(&change);
                happened.push(change);
            } else if let Some(previous) = previous {
                // As above: one save finishes before the next begins.
                self.base.assume(previous);
                happened.push(previous.clone());
            }
        }
        record.changes = happened;
        if record.changes.is_empty() {
            return self.discard(&record);
        }
        record.state = TurnState::Active;
        self.complete(&mut record)
    }

    /// Whether an intended change reached the disk. If so, accepts it into the base.
    fn settle(&mut self, change: &Change) -> Result<bool, SessionError> {
        let Ok(path) = VaultPath::new(&change.path) else { return Ok(false) };
        let bytes = match self.vault.read(&path) {
            Ok(bytes) => bytes,
            Err(VaultError::Io(error)) if error.kind() == io::ErrorKind::NotFound => {
                if change.after.is_none() {
                    self.base.remove(&self.vault, &path);
                }
                return Ok(change.after.is_none());
            }
            Err(error) => return Err(error.into()),
        };
        if change.after != Some(FileVersion::of(&bytes)) {
            return Ok(false);
        }
        if let Some(from) = change.from.as_deref().and_then(|from| VaultPath::new(from).ok()) {
            // Another file just like it was in the way.
            if self.vault.find(&from).is_some() {
                return Ok(false);
            }
            self.base.rename(&from, &path);
        }
        self.base.put(&self.vault, &path, &bytes);
        Ok(true)
    }

    /// Records changes other programs have made. Returns the paths that changed since the last
    /// call, including any that another method noticed first.
    pub fn sync(&mut self) -> Result<Vec<VaultPath>, SessionError> {
        self.record_outside()?;
        Ok(std::mem::take(&mut self.unreported).into_iter().collect())
    }

    /// The files that anyone has changed, created or removed since the last call.
    pub fn take_changed(&mut self) -> BTreeSet<VaultPath> {
        std::mem::take(&mut self.changed)
    }

    pub(crate) fn record_outside(&mut self) -> Result<(), SessionError> {
        self.record_outside_with(&mut |_| true)
    }

    fn record_outside_with(
        &mut self,
        on_progress: &mut dyn FnMut(Progress) -> bool,
    ) -> Result<(), SessionError> {
        let changes = self.base.detect(&self.vault, on_progress)?;
        if changes.is_empty() {
            return Ok(());
        }
        let touched: BTreeSet<VaultPath> = changes
            .iter()
            .flat_map(|change| change.from.iter().chain([&change.path]))
            .filter_map(|path| VaultPath::new(path).ok())
            .collect();
        // Later edits to that note must start from the outside version, so they need a new turn.
        if self.editing.as_ref().is_some_and(|turn| touched.contains(&turn.path)) {
            self.end_turn()?;
        }
        let mut record = self.start_turn(Actor::External);
        for change in &changes {
            record.set_change(change.clone());
        }
        record.state = record.state.transition(TurnState::Completed)?;
        record.completed = Some(format_time(&(self.clock)()));
        self.keep_outside(&changes);
        self.store(&record)?;
        self.base.accept(&self.vault, &changes);
        self.base.save(&self.vault)?;
        self.changed.extend(touched.iter().cloned());
        self.unreported.extend(touched);
        Ok(())
    }
}

/// Two spellings of one file must not be leased separately on a case-insensitive disk.
fn lease_key(path: &VaultPath) -> String {
    path.as_str().to_lowercase()
}

/// What follows `folder` in `path`: empty if they are equal, `None` if `path` is elsewhere.
fn within<'a>(folder: &VaultPath, path: &'a VaultPath) -> Option<&'a str> {
    path.as_str()
        .strip_prefix(folder.as_str())
        .filter(|rest| rest.is_empty() || rest.starts_with('/'))
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::Op;

    fn remove(path: &Path) -> io::Result<()> {
        if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }
    }

    struct Fixture {
        dir: tempfile::TempDir,
        session: Session,
        now: Arc<Mutex<ZonedDateTime>>,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let start: ZonedDateTime = "2026-12-09T19:04:11-07:00[America/Denver]".parse().unwrap();
            let now = Arc::new(Mutex::new(start));
            let shared = now.clone();
            let clock: Clock = Box::new(move || shared.lock().unwrap().clone());
            let session = Session::with_clock(dir.path(), remove, clock).unwrap();
            Self { dir, session, now }
        }

        fn wait(&self, duration: SignedDuration) {
            let mut now = self.now.lock().unwrap();
            *now = now.checked_add(duration).unwrap();
        }

        /// Writes directly to disk, as another program would.
        fn write(&self, path: &str, text: &str) {
            let file = self.dir.path().join(path);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }

        /// Opens a note and saves `text` to it.
        fn edit(&mut self, name: &str, text: &str) {
            let note = self.session.open_note(&path(name)).unwrap();
            self.session.save_note(&path(name), text, note.hash).unwrap();
        }

        fn read(&self, path: &str) -> String {
            fs::read_to_string(self.dir.path().join(path)).unwrap()
        }

        /// The human's turns.
        fn records(&self) -> Vec<TurnRecord> {
            let all = self.all_records().into_iter();
            all.filter(|record| record.actor != Actor::External).collect()
        }

        fn external(&self) -> Vec<TurnRecord> {
            let all = self.all_records().into_iter();
            all.filter(|record| record.actor == Actor::External).collect()
        }

        /// Closes the vault without ending the turn, as a crash would, and opens it again.
        fn crash(&mut self) {
            let spare = tempfile::tempdir().unwrap();
            self.session = Session::open(spare.path()).unwrap();
            let shared = self.now.clone();
            let clock: Clock = Box::new(move || shared.lock().unwrap().clone());
            self.session = Session::with_clock(self.dir.path(), remove, clock).unwrap();
        }

        /// Stops part-way through saving `text`, before or after the note is written.
        fn crash_saving(&mut self, name: &str, text: &str, written: bool) {
            if self.session.editing.as_ref().is_some_and(|turn| turn.path != path(name)) {
                self.session.end_turn().unwrap();
            }
            let before = self.read(name);
            let editing = self.session.editing.as_ref().filter(|turn| turn.path == path(name));
            let previous = editing.map(|turn| turn.record.clone());
            let original =
                editing.map_or_else(|| before.clone().into_bytes(), |turn| turn.original.clone());
            let mut record = match &previous {
                Some(record) => record.clone(),
                None => self.session.start_turn(Actor::Human("local".into())),
            };
            record.set_change(Change::modified(&path(name), &original, text.as_bytes()));
            self.session.begin(&record, previous.as_ref()).unwrap();
            if written {
                let expected = ContentHash::of(before.as_bytes());
                self.session.vault.replace(&path(name), text.as_bytes(), expected).unwrap();
            }
            self.crash();
        }

        fn all_records(&self) -> Vec<TurnRecord> {
            fn files(dir: PathBuf, found: &mut Vec<TurnRecord>) {
                for entry in fs::read_dir(dir).into_iter().flatten() {
                    let path = entry.unwrap().path();
                    if path.is_dir() {
                        files(path, found);
                    } else {
                        found.push(TurnRecord::parse(&fs::read(path).unwrap()).unwrap());
                    }
                }
            }
            let mut found = Vec::new();
            files(self.dir.path().join(".nomoji/turns"), &mut found);
            found.sort_by(|a, b| a.turn.cmp(&b.turn));
            found
        }
    }

    fn path(raw: &str) -> VaultPath {
        VaultPath::new(raw).unwrap()
    }

    fn agent() -> Actor {
        Actor::Agent("test".into())
    }

    #[test]
    fn saves_to_one_note_become_one_change() {
        let mut f = Fixture::new();
        f.write("a.md", "one\n");
        f.edit("a.md", "two\n");
        f.edit("a.md", "three\n");
        assert_eq!(f.records()[0].state, TurnState::Active);
        f.session.close_note(&path("a.md")).unwrap();

        let [record] = &f.records()[..] else { panic!("expected one turn") };
        assert_eq!(record.state, TurnState::Completed);
        assert_eq!(record.actor, Actor::Human("local".into()));
        assert_eq!(record.scope, ["a.md"]);
        let [change] = &record.changes[..] else { panic!("expected one change") };
        assert_eq!(change.op, Op::Modified);
        assert_eq!(change.diff.as_deref(), Some("@@ -1 +1 @@\n-one\n+three\n"));
        assert_eq!(f.read("a.md"), "three\n");
    }

    #[test]
    fn a_turn_ends_when_idle_or_when_another_note_is_edited() {
        let mut f = Fixture::new();
        f.write("a.md", "");
        f.write("b.md", "");
        f.edit("a.md", "1");
        f.wait(IDLE_TIMEOUT - SignedDuration::from_secs(1));
        f.edit("a.md", "2");
        assert_eq!(f.records().len(), 1);
        f.wait(IDLE_TIMEOUT);
        f.edit("a.md", "3");
        f.wait(SignedDuration::from_secs(1));
        f.edit("b.md", "1");

        let states: Vec<_> = f.records().iter().map(|record| record.state).collect();
        assert_eq!(states, [TurnState::Completed, TurnState::Completed, TurnState::Active]);
    }

    #[test]
    fn undoing_every_edit_leaves_no_turn() {
        let mut f = Fixture::new();
        f.write("a.md", "one");
        f.edit("a.md", "two");
        f.edit("a.md", "one");
        f.session.end_turn().unwrap();
        assert_eq!(f.records(), []);
    }

    #[test]
    fn a_stale_save_writes_nothing_and_records_nothing() {
        let mut f = Fixture::new();
        f.write("a.md", "one");
        let note = f.session.open_note(&path("a.md")).unwrap();
        f.write("a.md", "theirs");
        // Even when the buffer is unchanged, the caller must learn that the disk moved on.
        for text in ["ours", "one"] {
            let error = f.session.save_note(&path("a.md"), text, note.hash).unwrap_err();
            assert!(matches!(error, SessionError::Vault(VaultError::Stale(_))));
        }
        assert_eq!(f.read("a.md"), "theirs");
        assert_eq!(f.records(), []);
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_save_restores_the_record() {
        use std::os::unix::fs::PermissionsExt;
        let mut f = Fixture::new();
        f.write("a.md", "one");
        f.edit("a.md", "two");
        let before = f.records();
        let file = f.dir.path().join("a.md");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o444)).unwrap();
        let hash = ContentHash::of(b"two");
        assert!(f.session.save_note(&path("a.md"), "three", hash).is_err());
        assert_eq!(f.records(), before);
        assert_eq!(f.read("a.md"), "two");
    }

    #[test]
    fn only_one_actor_can_hold_a_note() {
        let mut f = Fixture::new();
        f.write("a.md", "one");
        f.session.open_note(&path("a.md")).unwrap();
        let error = f.session.acquire_lease(&path("A.md"), &agent()).unwrap_err();
        assert!(matches!(error, SessionError::LeaseHeld { holder: Actor::Human(_), .. }));
        f.session.release_lease(&path("a.md"), &agent());
        assert!(f.session.acquire_lease(&path("a.md"), &agent()).is_err());

        f.session.close_note(&path("a.md")).unwrap();
        f.session.acquire_lease(&path("a.md"), &agent()).unwrap();
        assert!(matches!(
            f.session.open_note(&path("a.md")),
            Err(SessionError::LeaseHeld { holder: Actor::Agent(_), .. })
        ));
        assert!(matches!(
            f.session.move_entry(&path("a.md"), &path("b.md"), &[]),
            Err(SessionError::LeaseHeld { .. })
        ));
        let hash = ContentHash::of(b"one");
        assert!(matches!(
            f.session.save_note(&path("a.md"), "two", hash),
            Err(SessionError::NotOpen(_))
        ));
        assert_eq!(f.read("a.md"), "one");
    }

    #[test]
    fn moving_a_folder_records_each_file_and_moves_its_leases() {
        let mut f = Fixture::new();
        f.write("old/a.md", "a");
        f.write("old/sub/b.md", "b");
        f.write("older.md", "untouched");
        f.edit("old/a.md", "edited");
        f.wait(SignedDuration::from_secs(1));
        f.session.move_entry(&path("old"), &path("new/place"), &[]).unwrap();

        let [edit, moved] = &f.records()[..] else { panic!("expected two turns") };
        assert_eq!((edit.state, moved.state), (TurnState::Completed, TurnState::Completed));
        let moves: Vec<_> =
            moved.changes.iter().map(|c| (c.op, c.from.as_deref(), c.path.as_str())).collect();
        assert_eq!(
            moves,
            [
                (Op::Renamed, Some("old/a.md"), "new/place/a.md"),
                (Op::Renamed, Some("old/sub/b.md"), "new/place/sub/b.md"),
            ]
        );
        assert_eq!(f.read("new/place/a.md"), "edited");
        assert!(f.session.lease_holder(&path("new/place/a.md")).is_some());
        assert!(f.session.lease_holder(&path("old/a.md")).is_none());
    }

    #[test]
    fn create_records_a_turn_only_if_it_succeeds() {
        let mut f = Fixture::new();
        f.session.create_note(&path("a.md"), "one").unwrap();
        f.wait(SignedDuration::from_secs(1));
        assert!(f.session.create_note(&path("a.md"), "two").is_err());
        let [record] = &f.records()[..] else { panic!("expected one turn") };
        assert_eq!(record.changes[0].op, Op::Created);
        assert_eq!(record.changes[0].before, None);
        assert_eq!(f.read("a.md"), "one");
    }

    /// Each change as its operation, path and diff.
    fn summary(record: &TurnRecord) -> Vec<(Op, &str, Option<&str>)> {
        let changes = record.changes.iter();
        changes.map(|c| (c.op, c.path.as_str(), c.diff.as_deref())).collect()
    }

    #[test]
    fn opening_a_vault_records_nothing_and_notices_nothing_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "one").unwrap();
        let mut session = Session::open(dir.path()).unwrap();
        let note = session.open_note(&path("a.md")).unwrap();
        session.save_note(&path("a.md"), "two", note.hash).unwrap();
        session.create_note(&path("b.md"), "b").unwrap();
        session.move_entry(&path("b.md"), &path("c.md"), &[]).unwrap();
        assert_eq!(session.sync().unwrap(), []);
        drop(session);
        assert_eq!(Session::open(dir.path()).unwrap().sync().unwrap(), []);
    }

    #[test]
    fn outside_changes_are_recorded_whether_open_or_closed() {
        for closed in [false, true] {
            let mut f = Fixture::new();
            for name in ["edit.md", "delete.md", "move.md"] {
                f.write(name, &format!("{name}\n"));
            }
            f.session.sync().unwrap();
            let seeded = f.external().len();

            f.write("edit.md", "changed\n");
            f.write("new.md", "new\n");
            fs::remove_file(f.dir.path().join("delete.md")).unwrap();
            fs::rename(f.dir.path().join("move.md"), f.dir.path().join("moved.md")).unwrap();
            if closed {
                f.crash();
            } else {
                assert_eq!(f.session.sync().unwrap().len(), 5);
            }

            let records = f.external();
            assert_eq!(records.len(), seeded + 1, "closed: {closed}");
            let record = records.last().unwrap();
            assert_eq!(record.state, TurnState::Completed);
            let mut found = summary(record);
            found.sort_by_key(|change| change.1);
            assert_eq!(
                found,
                [
                    (Op::Deleted, "delete.md", Some("@@ -1 +0,0 @@\n-delete.md\n")),
                    (Op::Modified, "edit.md", Some("@@ -1 +1 @@\n-edit.md\n+changed\n")),
                    (Op::Renamed, "moved.md", Some("")),
                    (Op::Created, "new.md", Some("@@ -0,0 +1 @@\n+new\n")),
                ]
            );
            assert_eq!(f.session.sync().unwrap(), []);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_replacement_of_the_same_size_and_modification_time_is_noticed() {
        let mut f = Fixture::new();
        let long_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        for (name, text) in [("a.md", "1"), ("b.md", "2")] {
            f.write(name, text);
            let file = fs::File::options().write(true).open(f.dir.path().join(name)).unwrap();
            file.set_modified(long_ago).unwrap();
        }
        // The first sync records the files and the second learns their times.
        f.session.sync().unwrap();
        f.session.sync().unwrap();
        fs::rename(f.dir.path().join("b.md"), f.dir.path().join("a.md")).unwrap();
        assert_eq!(f.session.sync().unwrap(), [path("a.md"), path("b.md")]);
    }

    #[test]
    fn outside_changes_noticed_by_another_method_are_still_reported() {
        let mut f = Fixture::new();
        f.write("a.md", "one");
        f.session.create_note(&path("b.md"), "").unwrap();
        assert_eq!(f.session.sync().unwrap(), [path("a.md")]);
        assert_eq!(f.session.sync().unwrap(), []);
    }

    #[test]
    fn drafts_outlive_a_crash_until_removed() {
        let mut f = Fixture::new();
        f.session.save_draft(&path("a.md"), "one").unwrap();
        f.session.save_draft(&path("a.md"), "two").unwrap();
        f.session.save_draft(&path("gone/b.md"), "b").unwrap();
        f.crash();
        let expected = [("a.md", "two"), ("gone/b.md", "b")];
        let expected = expected.map(|(path, text)| (path.to_owned(), text.to_owned()));
        assert_eq!(f.session.drafts().unwrap(), BTreeMap::from(expected));

        f.session.remove_draft(&path("a.md")).unwrap();
        f.session.remove_draft(&path("a.md")).unwrap();
        f.session.remove_draft(&path("gone/b.md")).unwrap();
        assert!(f.session.drafts().unwrap().is_empty());
        assert!(!f.dir.path().join(".nomoji/drafts.json").exists());
        // Keeping a draft changes no note.
        assert!(f.all_records().is_empty());
    }

    #[test]
    fn unreadable_drafts_are_never_overwritten() {
        let mut f = Fixture::new();
        f.write(".nomoji/drafts.json", "{damaged");
        assert!(matches!(f.session.drafts(), Err(SessionError::Drafts(_))));
        assert!(f.session.save_draft(&path("a.md"), "a").is_err());
        assert_eq!(f.read(".nomoji/drafts.json"), "{damaged");
    }

    #[test]
    fn an_outside_edit_during_a_turn_keeps_both_sides() {
        let mut f = Fixture::new();
        f.write("a.md", "one\n");
        f.edit("a.md", "mine 1\n");
        f.write("a.md", "theirs\n");
        let hash = ContentHash::of(b"mine 1\n");
        assert!(f.session.save_note(&path("a.md"), "mine 2\n", hash).is_err());
        assert_eq!(f.session.sync().unwrap(), [path("a.md")]);
        // The human keeps their own version.
        let hash = ContentHash::of(b"theirs\n");
        f.session.save_note(&path("a.md"), "mine 2\n", hash).unwrap();

        let records = f.all_records();
        let diffs: Vec<_> = records.iter().map(|r| r.changes[0].diff.as_deref().unwrap()).collect();
        assert_eq!(diffs[1], "@@ -1 +1 @@\n-one\n+mine 1\n");
        assert_eq!(diffs[2], "@@ -1 +1 @@\n-mine 1\n+theirs\n");
        assert_eq!(diffs[3], "@@ -1 +1 @@\n-theirs\n+mine 2\n");
    }

    #[test]
    fn saving_over_an_outside_edit_records_it_even_without_a_sync() {
        let mut f = Fixture::new();
        f.write("a.md", "one\n");
        f.edit("a.md", "mine\n");
        f.write("a.md", "theirs\n");
        let hash = ContentHash::of(b"theirs\n");
        f.session.save_note(&path("a.md"), "mine again\n", hash).unwrap();
        let external = f.external();
        let last = external.last().unwrap();
        assert_eq!(summary(last)[0].2, Some("@@ -1 +1 @@\n-mine\n+theirs\n"));
    }

    #[test]
    fn an_interrupted_save_is_recorded_only_if_it_was_written() {
        for (written, expected) in [(false, "one"), (true, "two")] {
            let mut f = Fixture::new();
            f.write("a.md", "one");
            f.session.sync().unwrap();
            let external = f.external().len();
            f.crash_saving("a.md", "two", written);
            assert_eq!(f.read("a.md"), expected);
            assert_eq!(f.external().len(), external, "a NOMOJI write was blamed on another app");
            let states: Vec<_> = f.records().iter().map(|record| record.state).collect();
            assert_eq!(states, vec![TurnState::Completed; usize::from(written)]);
        }
    }

    #[test]
    fn an_interrupted_second_save_keeps_the_first() {
        let mut f = Fixture::new();
        f.write("a.md", "one\n");
        f.edit("a.md", "two\n");
        let external = f.external().len();
        f.crash_saving("a.md", "three\n", false);
        let [record] = &f.records()[..] else { panic!("expected one turn") };
        assert_eq!(record.state, TurnState::Completed);
        assert_eq!(summary(record)[0].2, Some("@@ -1 +1 @@\n-one\n+two\n"));
        assert_eq!(f.external().len(), external);
    }

    #[test]
    fn a_vault_opens_in_one_place_at_a_time() {
        let f = Fixture::new();
        assert!(matches!(Session::open(f.dir.path()), Err(SessionError::AlreadyOpen)));
    }

    #[test]
    fn opening_can_be_cancelled_and_tried_again() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["a.md", "b.md", "c.md"] {
            fs::write(dir.path().join(name), name).unwrap();
        }
        let mut totals = BTreeSet::new();
        let mut stop_at_second = |progress: Progress| {
            totals.extend(progress.total);
            progress.total.is_none() || progress.done < 2
        };
        let error = Session::open_with_progress(dir.path(), remove, &mut stop_at_second).err();
        assert!(matches!(error, Some(SessionError::Vault(VaultError::Cancelled))));
        assert_eq!(totals, [3].into());
        let vault = Vault::open(dir.path()).unwrap();
        assert!(!Session::has_opened(&vault).unwrap());

        let mut session = Session::open(dir.path()).unwrap();
        assert!(Session::has_opened(&vault).unwrap());
        assert_eq!(session.sync().unwrap(), []);
    }

    #[test]
    fn losing_the_cache_loses_no_notes() {
        let mut f = Fixture::new();
        f.write("a.md", "one");
        f.edit("a.md", "two");
        f.session.end_turn().unwrap();
        fs::remove_dir_all(f.dir.path().join(".nomoji/cache")).unwrap();
        f.wait(SignedDuration::from_secs(1));
        f.crash();
        assert_eq!(f.read("a.md"), "two");
        f.write("a.md", "three");
        f.session.sync().unwrap();
        let external = f.external();
        let diff = summary(external.last().unwrap())[0].2.unwrap();
        assert!(diff.contains("-two") && diff.contains("+three"), "{diff}");
    }

    #[test]
    fn finished_saves_survive_an_outside_change_and_a_crash() {
        for delete in [false, true] {
            let mut f = Fixture::new();
            f.write("a.md", "one\n");
            f.edit("a.md", "two\n");
            f.edit("a.md", "three\n");
            if delete {
                fs::remove_file(f.dir.path().join("a.md")).unwrap();
            } else {
                f.write("a.md", "theirs\n");
            }
            f.crash();
            let [record] = &f.records()[..] else { panic!("expected one turn") };
            assert_eq!(summary(record)[0].2, Some("@@ -1 +1 @@\n-one\n+three\n"));
            let external = f.external();
            let diff = summary(external.last().unwrap())[0].2.unwrap();
            assert!(diff.contains("-three\n"), "{diff}");
        }
    }

    #[test]
    fn trashing_a_folder_records_what_was_in_it() {
        let mut f = Fixture::new();
        f.write("f/a.md", "one\n");
        f.write("f/b.md", "b\n");
        f.edit("f/a.md", "two\n");
        f.session.sync().unwrap();
        f.session.trash_entry(&path("f")).unwrap();
        assert!(!f.dir.path().join("f").exists());
        assert_eq!(f.session.sync().unwrap(), []);
        assert_eq!(f.session.lease_holder(&path("f/a.md")), None);
        let [_edit, trashed] = &f.records()[..] else { panic!("expected two turns") };
        assert_eq!(
            summary(trashed),
            [
                (Op::Deleted, "f/a.md", Some("@@ -1 +0,0 @@\n-two\n")),
                (Op::Deleted, "f/b.md", Some("@@ -1 +0,0 @@\n-b\n")),
            ]
        );
        assert!(f.session.trash_entry(&path("f")).is_err());
    }

    #[test]
    fn an_interrupted_deletion_is_recorded_only_if_it_happened() {
        for happened in [false, true] {
            let mut f = Fixture::new();
            f.write("a.md", "one\n");
            f.session.sync().unwrap();
            let external = f.external().len();
            let mut record = f.session.start_turn(Actor::Human("local".into()));
            record.set_change(f.session.base.deletion(&f.session.vault, &path("a.md")).unwrap());
            f.session.begin(&record, None).unwrap();
            if happened {
                fs::remove_file(f.dir.path().join("a.md")).unwrap();
            }
            f.crash();
            assert_eq!(f.records().len(), usize::from(happened));
            assert_eq!(f.external().len(), external);
        }
    }

    /// Stops a move after `writes` of its writes. Returns whether it finished anyway.
    fn crash_moving(f: &mut Fixture, from: &str, to: &str, edits: &[Edit], writes: usize) -> bool {
        f.session.writes_before_crash = Some(writes);
        let session = std::panic::AssertUnwindSafe(&mut f.session);
        let moving = move || { session }.0.move_entry(&path(from), &path(to), edits).is_ok();
        let finished = std::panic::catch_unwind(moving);
        f.session.writes_before_crash = None;
        f.crash();
        finished.unwrap_or(false)
    }

    fn edit_of(name: &str, before: &str, after: &str) -> Edit {
        let expected = ContentHash::of(before.as_bytes());
        Edit { path: path(name), expected, content: after.into() }
    }

    #[test]
    fn a_move_and_its_edits_are_one_turn() {
        let mut f = Fixture::new();
        f.write("a.md", "[[a]]\n");
        f.write("b.md", "[[a]]\n");
        f.session.sync().unwrap();
        f.session.take_changed();
        f.session.open_note(&path("b.md")).unwrap();
        let edits = ["a.md", "b.md"].map(|name| edit_of(name, "[[a]]\n", "[[x]]\n"));
        assert_eq!(f.session.move_entry(&path("a.md"), &path("x.md"), &edits).unwrap(), []);
        assert_eq!((f.read("x.md"), f.read("b.md")), ("[[x]]\n".into(), "[[x]]\n".into()));
        let [record] = &f.records()[..] else { panic!("expected one turn") };
        let diff = Some("@@ -1 +1 @@\n-[[a]]\n+[[x]]\n");
        assert_eq!(summary(record), [(Op::Renamed, "x.md", diff), (Op::Modified, "b.md", diff)]);
        assert_eq!(f.session.sync().unwrap(), []);
        assert_eq!(f.session.take_changed(), ["a.md", "b.md", "x.md"].map(path).into());
    }

    #[test]
    fn an_edit_that_never_happened_is_not_recorded_because_another_file_is_just_like_it() {
        let mut f = Fixture::new();
        f.write("a.md", "a");
        f.write("b.md", "old");
        f.write("c.md", "new");
        f.session.sync().unwrap();
        // Stops before the move, before the edit's record, then before the edit.
        assert!(!crash_moving(&mut f, "a.md", "x.md", &[edit_of("b.md", "old", "new")], 3));
        assert_eq!(f.read("b.md"), "old");
        let edited = |record: &TurnRecord| record.changes.iter().any(|c| c.path == "b.md");
        assert!(!f.records().iter().any(edited));
        assert_eq!(f.external().iter().filter(|record| edited(record)).count(), 1);
    }

    #[test]
    fn a_move_whose_edits_are_out_of_date_does_nothing() {
        let mut f = Fixture::new();
        f.write("a.md", "a");
        f.write("b.md", "newer");
        let edits = [edit_of("b.md", "older", "lost")];
        let error = f.session.move_entry(&path("a.md"), &path("x.md"), &edits).unwrap_err();
        assert!(matches!(error, SessionError::Vault(VaultError::Stale(_))));
        assert_eq!((f.read("a.md"), f.read("b.md")), ("a".into(), "newer".into()));
        assert_eq!(f.records().len(), 0);
    }

    #[test]
    fn an_interrupted_move_records_only_what_happened() {
        for writes in 0.. {
            let mut f = Fixture::new();
            f.write("a.md", "a\n");
            f.write("b.md", "b\n");
            f.write("c.md", "c\n");
            f.session.sync().unwrap();
            let external = f.external().len();
            let edits = ["a.md", "b.md", "c.md"]
                .map(|name| edit_of(name, &name.replace(".md", "\n"), &format!("new {name}")));
            let finished = crash_moving(&mut f, "a.md", "x.md", &edits, writes);
            // Nothing is mistaken for another program's change.
            assert_eq!(f.external().len(), external, "{writes}");
            let moved = f.dir.path().join("x.md").exists();
            assert_eq!(f.records().len(), usize::from(moved), "{writes}");
            let recorded = f.records().first().map_or(0, |record| {
                record.changes.iter().filter(|change| change.before != change.after).count()
            });
            let files = ["x.md", "b.md", "c.md"].into_iter();
            let on_disk =
                files.filter(|n| *n != "x.md" || moved).filter(|n| f.read(n).starts_with("new"));
            assert_eq!(recorded, on_disk.count(), "{writes}");
            if finished {
                assert_eq!(recorded, 3);
                return;
            }
        }
    }

    mod replay {
        use std::collections::BTreeMap;

        use proptest::prelude::*;

        use super::*;

        #[derive(Debug, Clone)]
        enum Step {
            Edit(usize, u8),
            Create(usize, u8),
            Move(usize, usize),
            Trash(usize),
            OutsideWrite(usize, u8),
            OutsideDelete(usize),
            OutsideMove(usize, usize),
            Sync,
            Idle,
            Crash,
            CrashSaving(usize, u8, bool),
            /// Moves the first and edits that and the third, perhaps stopping part-way.
            MoveAndEdit(usize, usize, usize, u8, usize),
        }

        const NAMES: [&str; 4] = ["a.md", "b.md", "f/a.md", "f/b.md"];

        fn step() -> impl Strategy<Value = Step> {
            let name = || 0..NAMES.len();
            let text = || 0..3u8;
            prop_oneof![
                4 => (name(), text()).prop_map(|(n, t)| Step::Edit(n, t)),
                2 => (name(), text()).prop_map(|(n, t)| Step::Create(n, t)),
                1 => (name(), name()).prop_map(|(a, b)| Step::Move(a, b)),
                1 => name().prop_map(Step::Trash),
                3 => (name(), text()).prop_map(|(n, t)| Step::OutsideWrite(n, t)),
                1 => name().prop_map(Step::OutsideDelete),
                1 => (name(), name()).prop_map(|(a, b)| Step::OutsideMove(a, b)),
                1 => Just(Step::Sync),
                1 => Just(Step::Idle),
                1 => Just(Step::Crash),
                1 => (name(), text(), any::<bool>())
                    .prop_map(|(n, t, w)| Step::CrashSaving(n, t, w)),
                2 => (name(), name(), name(), text(), 0..8usize)
                    .prop_map(|(a, b, c, t, w)| Step::MoveAndEdit(a, b, c, t, w)),
            ]
        }

        /// Steps that make no sense in the current state fail, and must leave no trace.
        fn run(f: &mut Fixture, step: Step) {
            let file = |f: &Fixture, n: usize| f.dir.path().join(NAMES[n]);
            match step {
                Step::Edit(n, t) => {
                    if let Ok(note) = f.session.open_note(&path(NAMES[n])) {
                        f.session.save_note(&path(NAMES[n]), &t.to_string(), note.hash).unwrap();
                    }
                }
                Step::Create(n, t) => {
                    let _ = f.session.create_note(&path(NAMES[n]), &t.to_string());
                }
                Step::Move(a, b) => {
                    let _ = f.session.move_entry(&path(NAMES[a]), &path(NAMES[b]), &[]);
                }
                Step::MoveAndEdit(a, b, c, t, writes) => {
                    f.session.sync().unwrap();
                    let notes = BTreeSet::from([NAMES[a], NAMES[c]]);
                    let exists = |name: &&str| f.dir.path().join(name).exists();
                    let edits: Vec<_> = notes
                        .into_iter()
                        .filter(exists)
                        .map(|name| edit_of(name, &f.read(name), &format!("edited {t}")))
                        .collect();
                    crash_moving(f, NAMES[a], NAMES[b], &edits, writes);
                }
                Step::Trash(n) => {
                    let _ = f.session.trash_entry(&path(NAMES[n]));
                }
                Step::OutsideWrite(n, t) => f.write(NAMES[n], &t.to_string()),
                Step::OutsideDelete(n) => {
                    let _ = fs::remove_file(file(f, n));
                }
                Step::OutsideMove(a, b) => {
                    let _ = fs::rename(file(f, a), file(f, b));
                }
                Step::Sync => {
                    f.session.sync().unwrap();
                }
                Step::Idle => f.wait(IDLE_TIMEOUT),
                Step::Crash => f.crash(),
                Step::CrashSaving(n, t, written) => {
                    f.session.sync().unwrap();
                    if file(f, n).exists() {
                        f.crash_saving(NAMES[n], &t.to_string(), written);
                    }
                }
            }
        }

        proptest! {
            #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

            /// Replaying every change record, in order, arrives at exactly what is on disk.
            #[test]
            fn the_records_account_for_every_change(
                steps in prop::collection::vec(step(), 1..20),
            ) {
                let mut f = Fixture::new();
                for step in steps {
                    run(&mut f, step);
                }
                f.session.sync().unwrap();

                let mut files: BTreeMap<String, FileVersion> = BTreeMap::new();
                for record in f.all_records() {
                    for change in record.changes {
                        let source = change.from.as_ref().unwrap_or(&change.path);
                        prop_assert_eq!(files.remove(source), change.before);
                        if let Some(after) = change.after {
                            prop_assert_eq!(files.insert(change.path, after), None);
                        }
                    }
                }
                let mut disk = BTreeMap::new();
                for entry in f.session.vault.scan().unwrap().entries {
                    if entry.kind == EntryKind::File {
                        let bytes = f.session.vault.read(&entry.path).unwrap();
                        disk.insert(entry.path.to_string(), FileVersion::of(&bytes));
                    }
                }
                prop_assert_eq!(files, disk);
            }
        }
    }
}
