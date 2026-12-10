use std::collections::HashMap;
use std::io;
use std::path::Path;

use jiff::{SignedDuration, ZonedDateTime};
use nomoji_vault::{ContentHash, EntryKind, Vault, VaultError, VaultPath};
use thiserror::Error;

use crate::record::format_time;
use crate::{Actor, Change, InvalidTransition, TurnRecord, TurnState};

/// How long after the last edit a human turn ends.
pub const IDLE_TIMEOUT: SignedDuration = SignedDuration::from_mins(2);

#[derive(Debug, Error)]
pub enum SessionError {
    #[error("{path} is being edited by {holder}")]
    LeaseHeld { path: VaultPath, holder: Actor },
    #[error("{0} is not open for editing")]
    NotOpen(VaultPath),
    #[error("{0} is not a text file")]
    NotText(VaultPath),
    #[error("could not write the change record")]
    Record(#[from] serde_json::Error),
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

type Clock = Box<dyn Fn() -> ZonedDateTime + Send>;

/// An open vault: the only way to change its files.
pub struct Session {
    vault: Vault,
    human: Actor,
    clock: Clock,
    leases: HashMap<String, Actor>,
    editing: Option<HumanTurn>,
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
        Self::with_clock(root, Box::new(ZonedDateTime::now))
    }

    fn with_clock(root: &Path, clock: Clock) -> Result<Self, SessionError> {
        Ok(Self {
            vault: Vault::open(root)?,
            human: Actor::Human("local".to_owned()),
            clock,
            leases: HashMap::new(),
            editing: None,
        })
    }

    pub fn vault(&self) -> &Vault {
        &self.vault
    }

    /// Reads a note and takes its write lease for the human.
    pub fn open_note(&mut self, path: &VaultPath) -> Result<Note, SessionError> {
        let bytes = self.vault.read(path)?;
        let hash = ContentHash::of(&bytes);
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

        let now = (self.clock)();
        let previous = self.editing.as_ref().map(|turn| turn.record.clone());
        let (mut record, original) = match &self.editing {
            Some(turn) => (turn.record.clone(), turn.original.clone()),
            None => (TurnRecord::start(self.human.clone(), &now), before),
        };
        record.set_change(Change::modified(path, &original, after));
        self.store(&record)?;
        if let Err(error) = self.vault.replace(path, after, expected) {
            // Report the failed save even if this fails too. Opening the vault repairs the record.
            let _ = match previous {
                Some(previous) => self.store(&previous),
                None => self.discard(&record),
            };
            return Err(error.into());
        }
        self.editing = Some(HumanTurn { path: path.clone(), record, original, last_edit: now });
        Ok(hash)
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
        let bytes = content.as_bytes();
        self.single_turn(vec![Change::created(path, bytes)], |vault| vault.create(path, bytes))
    }

    /// Creates a folder. Folders are not files, so this is not a turn.
    pub fn create_folder(&mut self, path: &VaultPath) -> Result<(), SessionError> {
        Ok(self.vault.create_folder(path)?)
    }

    /// Moves a note or a folder, as a turn of its own. The human's leases move with it.
    pub fn move_entry(&mut self, from: &VaultPath, to: &VaultPath) -> Result<(), SessionError> {
        let entries = self.vault.scan()?.entries;
        let mut moves = Vec::new();
        for entry in entries.into_iter().filter(|entry| entry.kind == EntryKind::File) {
            let Some(rest) = within(from, &entry.path) else { continue };
            if let Some(holder) = self.lease_holder(&entry.path).filter(|h| **h != self.human) {
                let holder = holder.clone();
                return Err(SessionError::LeaseHeld { path: entry.path, holder });
            }
            // Both halves are valid paths, so the result is too.
            if let Ok(target) = VaultPath::new(&format!("{to}{rest}")) {
                moves.push((entry.path, target));
            }
        }
        let mut changes = Vec::new();
        for (source, target) in &moves {
            changes.push(Change::renamed(source, target, &self.vault.read(source)?));
        }
        self.single_turn(changes, |vault| vault.rename(from, to))?;
        for (source, target) in &moves {
            if let Some(holder) = self.leases.remove(&lease_key(source)) {
                self.leases.insert(lease_key(target), holder);
            }
        }
        Ok(())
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
        write: impl FnOnce(&Vault) -> Result<(), VaultError>,
    ) -> Result<(), SessionError> {
        self.end_turn()?;
        if changes.is_empty() {
            return Ok(write(&self.vault)?);
        }
        let mut record = TurnRecord::start(self.human.clone(), &(self.clock)());
        changes.into_iter().for_each(|change| record.set_change(change));
        self.store(&record)?;
        if let Err(error) = write(&self.vault) {
            // As in `save_note`.
            let _ = self.discard(&record);
            return Err(error.into());
        }
        self.complete(&mut record)
    }

    fn complete(&self, record: &mut TurnRecord) -> Result<(), SessionError> {
        record.state = record.state.transition(TurnState::Completed)?;
        record.completed = Some(format_time(&(self.clock)()));
        self.store(record)
    }

    fn store(&self, record: &TurnRecord) -> Result<(), SessionError> {
        Ok(self.vault.write_state(&record.file_name(), &record.to_json()?)?)
    }

    fn discard(&self, record: &TurnRecord) -> Result<(), SessionError> {
        Ok(self.vault.remove_state(&record.file_name())?)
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
            let session = Session::with_clock(dir.path(), clock).unwrap();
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

        fn records(&self) -> Vec<TurnRecord> {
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
            f.session.move_entry(&path("a.md"), &path("b.md")),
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
        f.session.move_entry(&path("old"), &path("new/place")).unwrap();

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
}
