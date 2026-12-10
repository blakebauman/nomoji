//! Undoing a turn.

use std::collections::{BTreeMap, HashSet};

use nomoji_vault::{ContentHash, VaultError, VaultPath};

use crate::merge::{Chunk, merge};
use crate::record::FileVersion;
use crate::session::SessionError;
use crate::{Change, Op, Session, TurnState};

/// What reverting a turn would do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevertPlan {
    pub turn: String,
    pub files: Vec<RevertFile>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevertFile {
    /// Where the file is now or, if it is gone, where it was.
    pub path: VaultPath,
    /// What it holds now. `None` if it is gone.
    pub current: Option<ContentHash>,
    /// Whether it cannot have its old name back, because another file has it.
    pub name_taken: bool,
    pub step: RevertStep,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevertStep {
    /// It is already as it was.
    Nothing,
    Trash,
    /// Puts the file at `to`, with this content unless it has not changed.
    Restore {
        to: VaultPath,
        content: Option<Vec<u8>>,
    },
    /// The user must choose.
    Conflict {
        kind: Conflict,
        to: VaultPath,
        /// The content before the turn. `None` if the file did not exist.
        earlier: Option<Vec<u8>>,
        /// The current content with the turn undone, as far as that is possible. In each
        /// conflict, `ours` is the current text and `theirs` is from before the turn. Empty if
        /// there is nothing to combine.
        chunks: Vec<Chunk>,
    },
    /// The earlier content was not kept, so the file stays as it is.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Conflict {
    /// The turn's lines have changed since.
    Edited,
    /// The turn created the file, which has changed since.
    EditedSinceCreated,
    /// The file has been deleted since.
    Deleted,
    /// The turn deleted the file, and there is now another there.
    Replaced,
}

/// How to settle a conflict.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolution {
    /// Leave the file as it is.
    Keep,
    /// Make it as it was before the turn.
    Earlier,
    Text(String),
}

/// What to do to the disk, in order.
#[derive(Default)]
struct Writes {
    trash: Vec<VaultPath>,
    /// From and to.
    rename: Vec<(VaultPath, VaultPath)>,
    /// New files, and those to replace if they hold what is expected.
    content: Vec<(VaultPath, Vec<u8>, Option<ContentHash>)>,
}

impl Session {
    /// Works out how to revert a turn. Changes nothing.
    pub fn plan_revert(&mut self, id: &str) -> Result<RevertPlan, SessionError> {
        self.record_outside()?;
        if self.editing_turn() == Some(id) {
            self.end_turn()?;
        }
        let record = self.turn(id)?;
        if !matches!(record.state, TurnState::Completed | TurnState::Abandoned) {
            return Err(SessionError::NotRevertible(id.to_owned()));
        }
        let mut places = Vec::new();
        for change in &record.changes {
            places.push(match change.op {
                Op::Deleted => {
                    VaultPath::new(&change.path).ok().filter(|path| self.vault.find(path).is_some())
                }
                _ => self.locate(id, change)?,
            });
        }
        let mut files = Vec::new();
        for (change, place) in record.changes.iter().zip(&places) {
            if let Ok(path) = VaultPath::new(&change.path) {
                files.push((change.op, self.plan_file(change, place.clone(), path)?));
            }
        }
        // One that the turn deleted may have given its name to another that the turn changed. Then
        // they are one file, and what is in it may be all that is left of the first.
        let deleted = |op: Op, file: &RevertFile| op == Op::Deleted && file.current.is_some();
        let names: Vec<_> = files
            .iter()
            .filter(|(op, file)| deleted(*op, file))
            .map(|(_, file)| file.path.clone())
            .collect();
        let shared: Vec<_> = files
            .iter()
            .filter(|(op, file)| *op != Op::Deleted && names.contains(&file.path))
            .map(|(_, file)| file.path.clone())
            .collect();
        files.retain(|(op, file)| !(deleted(*op, file) && shared.contains(&file.path)));
        let files = files.into_iter().map(|(_, mut file)| {
            if shared.contains(&file.path) {
                file.step = match file.step {
                    RevertStep::Trash => RevertStep::Conflict {
                        kind: Conflict::EditedSinceCreated,
                        to: file.path.clone(),
                        earlier: None,
                        chunks: Vec::new(),
                    },
                    RevertStep::Restore { to, content } => RevertStep::Conflict {
                        kind: Conflict::Edited,
                        to,
                        earlier: content,
                        chunks: Vec::new(),
                    },
                    step => step,
                };
            }
            file
        });
        let files = files.collect();
        Ok(RevertPlan { turn: id.to_owned(), files })
    }

    /// `place` is where the file is now, and `path` is where the turn left it.
    fn plan_file(
        &self,
        change: &Change,
        place: Option<VaultPath>,
        path: VaultPath,
    ) -> Result<RevertFile, SessionError> {
        // Where the file was, there may now be another.
        let replaced = change.op != Op::Deleted && place.is_none() && self.taken(&path);
        let place = if replaced { Some(path.clone()) } else { place };
        let now = match &place {
            Some(place) => Some(self.vault.read(place)?),
            None => None,
        };
        let current = now.as_deref().map(ContentHash::of);
        let holds = |version: &Option<FileVersion>| {
            version.as_ref().is_some_and(|version| {
                current.is_some_and(|current| current.to_string() == version.sha256)
            })
        };
        let content = |version: &Option<FileVersion>| {
            if holds(version) { now.clone() } else { self.kept(&version.as_ref()?.sha256) }
        };
        let earlier = content(&change.before);
        let at = place.clone().unwrap_or_else(|| path.clone());
        let mut to = at.clone();
        let mut name_taken = false;
        if let Some(from) = change.from.as_deref().and_then(|from| VaultPath::new(from).ok()) {
            // Moved again since: leave it there.
            if at == path && !replaced {
                let same_file = from.as_str().eq_ignore_ascii_case(at.as_str());
                name_taken = !same_file && self.taken(&from);
                if !name_taken {
                    to = from;
                }
            }
        }
        let conflict =
            |kind, earlier, chunks| RevertStep::Conflict { kind, to: to.clone(), earlier, chunks };
        let step = match (change.op, &now) {
            (Op::Created, None) => RevertStep::Nothing,
            (Op::Created, _) if replaced => RevertStep::Nothing,
            _ if replaced && holds(&change.before) => RevertStep::Nothing,
            _ if replaced && earlier.is_none() => RevertStep::Unavailable,
            _ if replaced => conflict(Conflict::Replaced, earlier, Vec::new()),
            (Op::Created, Some(_)) if holds(&change.after) => RevertStep::Trash,
            (Op::Created, Some(_)) => conflict(Conflict::EditedSinceCreated, None, Vec::new()),
            (Op::Deleted, Some(_)) if holds(&change.before) => RevertStep::Nothing,
            (_, Some(_)) if change.before == change.after => match to == at {
                true => RevertStep::Nothing,
                false => RevertStep::Restore { to: to.clone(), content: None },
            },
            _ if earlier.is_none() => RevertStep::Unavailable,
            (Op::Deleted, None) => RevertStep::Restore { to: to.clone(), content: earlier },
            (Op::Deleted, Some(_)) => conflict(Conflict::Replaced, earlier, Vec::new()),
            (_, None) => conflict(Conflict::Deleted, earlier, Vec::new()),
            (_, Some(_)) if holds(&change.before) => match to == at {
                true => RevertStep::Nothing,
                false => RevertStep::Restore { to: to.clone(), content: None },
            },
            (_, Some(_)) if holds(&change.after) => {
                RevertStep::Restore { to: to.clone(), content: earlier }
            }
            (_, Some(now)) => {
                match (text(&content(&change.after)), text(&Some(now.clone())), text(&earlier)) {
                    (Some(left), Some(now), Some(before)) => {
                        let chunks = merge(&left, &now, &before);
                        match all_merged(&chunks) {
                            Some(merged) => RevertStep::Restore {
                                to: to.clone(),
                                content: (merged != now).then(|| merged.into_bytes()),
                            },
                            None => conflict(Conflict::Edited, earlier, chunks),
                        }
                    }
                    _ => conflict(Conflict::Edited, earlier, Vec::new()),
                }
            }
        };
        Ok(RevertFile { path: at, current, name_taken, step })
    }

    fn taken(&self, path: &VaultPath) -> bool {
        self.vault.find(path).is_some()
    }

    /// Reverts a turn, as a turn of the human's. `resolutions` settles each conflict, by path.
    /// Returns the files that changed at the last moment, which were left alone.
    ///
    /// `seen` is each file's path and current content in the plan that the user chose from. If it
    /// no longer holds, this does nothing and fails with [`VaultError::Stale`].
    pub fn revert(
        &mut self,
        id: &str,
        seen: &[(VaultPath, Option<ContentHash>)],
        resolutions: &BTreeMap<VaultPath, Resolution>,
    ) -> Result<Vec<VaultPath>, SessionError> {
        let plan = self.plan_revert(id)?;
        for (index, file) in plan.files.iter().enumerate() {
            if seen.get(index) != Some(&(file.path.clone(), file.current)) {
                return Err(VaultError::Stale(file.path.clone()).into());
            }
        }
        self.end_turn()?;

        let mut writes = Writes::default();
        for file in plan.files {
            let step = match file.step {
                RevertStep::Conflict { to, earlier, .. } => match resolutions.get(&file.path) {
                    None => return Err(SessionError::Unresolved(file.path)),
                    Some(Resolution::Keep) => RevertStep::Nothing,
                    Some(Resolution::Earlier) if earlier.is_none() => RevertStep::Trash,
                    Some(Resolution::Earlier) => RevertStep::Restore { to, content: earlier },
                    Some(Resolution::Text(text)) => {
                        RevertStep::Restore { to, content: Some(text.clone().into_bytes()) }
                    }
                },
                step => step,
            };
            let (path, current) = (file.path, file.current);
            match step {
                // No conflicts are left by now.
                RevertStep::Nothing | RevertStep::Unavailable | RevertStep::Conflict { .. } => {}
                RevertStep::Trash => writes.trash.push(path),
                RevertStep::Restore { to, content } => match (current, content) {
                    (None, Some(content)) => writes.content.push((to, content, None)),
                    (None, None) => {}
                    (Some(current), content) => {
                        if to != path {
                            writes.rename.push((path, to.clone()));
                        }
                        if let Some(content) = content.filter(|c| ContentHash::of(c) != current) {
                            writes.content.push((to, content, Some(current)));
                        }
                    }
                },
            }
        }
        let skipped = self.write_revert(&plan.turn, &writes)?;
        if skipped.is_empty() {
            self.mark_reverted(&plan.turn)?;
        }
        Ok(skipped)
    }

    /// Returns the files that could not be written.
    fn write_revert(
        &mut self,
        turn: &str,
        writes: &Writes,
    ) -> Result<Vec<VaultPath>, SessionError> {
        let mut record = self.start_turn(self.human.clone());
        record.reverts = Some(turn.to_owned());
        // Where each file that will have moved is now.
        let sources: BTreeMap<_, _> = writes.rename.iter().map(|(from, to)| (to, from)).collect();
        let source = |path| sources.get(path).copied().unwrap_or(path);

        let replaced = writes.content.iter().filter(|(.., expected)| expected.is_some());
        let leaving = writes.trash.iter().chain(replaced.map(|(path, ..)| source(path)));
        let leaving: Vec<_> = leaving.collect();
        for path in leaving.iter().copied().chain(writes.rename.iter().map(|(from, _)| from)) {
            self.check_writable(path)?;
        }
        self.keep_all(leaving.iter().map(|path| self.vault.read(path)))?;

        for path in &writes.trash {
            let bytes = self.vault.read(path)?;
            record.set_change(Change::deleted(path, (FileVersion::of(&bytes), Some(&bytes))));
        }
        for (from, to) in &writes.rename {
            let version = FileVersion::of(&self.vault.read(from)?);
            record.set_change(Change::renamed(from, to, version));
        }
        let only_moved = record.clone();
        for (path, content, expected) in &writes.content {
            let from = source(path);
            record.set_change(match expected {
                None => Change::created(path, content),
                Some(_) if from == path => Change::modified(path, &self.vault.read(path)?, content),
                Some(_) => {
                    Change::renamed_and_modified(from, path, &self.vault.read(from)?, content)
                }
            });
        }

        // Make room, then move, then write.
        let mut moved = only_moved;
        let mut skipped = Vec::new();
        if !moved.changes.is_empty() {
            self.before_write();
            self.begin(&moved, None)?;
            for path in &writes.trash {
                self.before_write();
                if self.trash_one(path).is_err() {
                    skipped.push(path.clone());
                }
            }
            for (from, to) in &writes.rename {
                self.before_write();
                if self.move_one(from, to).is_err() {
                    skipped.push(to.clone());
                }
            }
            // What failed did not happen.
            let failed: HashSet<_> = skipped.iter().map(VaultPath::as_str).collect();
            moved.changes.retain(|change| !failed.contains(change.path.as_str()));
            record.changes.retain(|change| !failed.contains(change.path.as_str()));
        }
        let content: Vec<_> = writes
            .content
            .iter()
            .filter(|(path, ..)| !skipped.contains(path))
            .map(|(path, bytes, expected)| (path.clone(), &bytes[..], *expected))
            .collect();
        if !content.is_empty() {
            self.before_write();
            self.begin(&record, Some(&moved))?;
            for path in self.write_all(&content) {
                record.changes.retain(|change| change.path != path.as_str());
                let moved = moved.changes.iter().find(|change| change.path == path.as_str());
                record.changes.extend(moved.cloned());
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

    fn trash_one(&mut self, path: &VaultPath) -> Result<(), VaultError> {
        self.vault.trash(path, self.trash)?;
        self.base.remove(&self.vault, path);
        self.drop_lease(path);
        self.changed.insert(path.clone());
        Ok(())
    }

    fn move_one(&mut self, from: &VaultPath, to: &VaultPath) -> Result<(), VaultError> {
        self.vault.rename(from, to)?;
        self.base.rename(from, to);
        self.move_lease(from, to);
        // Only tidying up.
        let _ = self.vault.remove_empty_folders(from.folder());
        self.changed.extend([from.clone(), to.clone()]);
        Ok(())
    }

    pub(crate) fn mark_reverted(&mut self, id: &str) -> Result<(), SessionError> {
        let mut record = self.turn(id)?;
        record.state = record.state.transition(TurnState::Reverted)?;
        self.store(&record)
    }
}

fn text(content: &Option<Vec<u8>>) -> Option<String> {
    String::from_utf8(content.clone()?).ok()
}

/// The whole text, if nothing is in conflict.
fn all_merged(chunks: &[Chunk]) -> Option<String> {
    let part = |chunk: &Chunk| match chunk {
        Chunk::Merged(text) => Some(text.clone()),
        Chunk::Conflict { .. } => None,
    };
    chunks.iter().map(part).collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    use nomoji_vault::EntryKind;
    use proptest::prelude::*;

    use super::*;
    use crate::{AgentWrite, Budget, Edit, Glob, TurnRecord, TurnRequest};

    struct Fixture {
        dir: tempfile::TempDir,
        session: Session,
    }

    fn path(raw: &str) -> VaultPath {
        VaultPath::new(raw).unwrap()
    }

    fn remove(path: &Path) -> std::io::Result<()> {
        if path.is_dir() { fs::remove_dir_all(path) } else { fs::remove_file(path) }
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let session = Session::open_with_trash(dir.path(), remove).unwrap();
            Self { dir, session }
        }

        fn last(&mut self) -> String {
            self.session.turns().unwrap().keys().last().unwrap().clone()
        }

        /// Each of these is a turn, and returns its id.
        fn create(&mut self, name: &str, text: &str) -> String {
            self.session.create_note(&path(name), text).unwrap();
            self.last()
        }

        fn edit(&mut self, name: &str, text: &str) -> String {
            let note = self.session.open_note(&path(name)).unwrap();
            self.session.save_note(&path(name), text, note.hash).unwrap();
            self.session.close_note(&path(name)).unwrap();
            self.last()
        }

        fn rename(&mut self, from: &str, to: &str) -> String {
            self.session.move_entry(&path(from), &path(to), &[]).unwrap();
            self.last()
        }

        fn trash(&mut self, name: &str) -> String {
            self.session.trash_entry(&path(name)).unwrap();
            self.last()
        }

        fn outside(&mut self, name: &str, text: &str) -> String {
            fs::write(self.dir.path().join(name), text).unwrap();
            self.session.sync().unwrap();
            self.last()
        }

        fn read(&self, name: &str) -> Option<String> {
            fs::read_to_string(self.dir.path().join(name)).ok()
        }

        /// The kinds of conflict there are.
        fn conflicts(&mut self, turn: &str) -> Vec<Conflict> {
            let files = self.session.plan_revert(turn).unwrap().files.into_iter();
            files
                .filter_map(|file| match file.step {
                    RevertStep::Conflict { kind, .. } => Some(kind),
                    _ => None,
                })
                .collect()
        }

        fn revert(&mut self, turn: &str, choice: &Resolution) -> Result<(), SessionError> {
            let plan = self.session.plan_revert(turn)?;
            let seen: Vec<_> = plan.files.iter().map(|f| (f.path.clone(), f.current)).collect();
            let choices = plan.files.iter().map(|f| (f.path.clone(), choice.clone())).collect();
            assert_eq!(self.session.revert(turn, &seen, &choices)?, []);
            Ok(())
        }

        /// Reverts without conflicts.
        fn undo(&mut self, turn: &str) {
            assert_eq!(self.conflicts(turn), []);
            self.revert(turn, &Resolution::Keep).unwrap();
        }

        fn disk(&self) -> BTreeMap<String, String> {
            let entries = self.session.vault.scan().unwrap().entries.into_iter();
            entries
                .filter(|entry| entry.kind == EntryKind::File)
                .map(|entry| (entry.path.to_string(), self.read(entry.path.as_str()).unwrap()))
                .collect()
        }

        /// What the records say is on disk, by hash.
        fn replayed(&mut self) -> BTreeMap<String, String> {
            let mut files = BTreeMap::new();
            for record in self.session.turns().unwrap().values() {
                for change in &record.changes {
                    let source = change.from.as_ref().unwrap_or(&change.path);
                    let before = change.before.as_ref().map(|version| version.sha256.clone());
                    assert_eq!(files.remove(source), before, "{record:?}");
                    if let Some(after) = &change.after {
                        let old = files.insert(change.path.clone(), after.sha256.clone());
                        assert_eq!(old, None, "{record:?}");
                    }
                }
            }
            files
        }

        fn check_records(&mut self) {
            let hash = |text: String| ContentHash::of(text.as_bytes()).to_string();
            let disk: BTreeMap<_, _> =
                self.disk().into_iter().map(|(name, text)| (name, hash(text))).collect();
            assert_eq!(self.replayed(), disk);
        }
    }

    #[test]
    fn each_kind_of_change_can_be_reverted_and_that_reverted_too() {
        let mut f = Fixture::new();
        let created = f.create("a.md", "one\n");
        f.undo(&created);
        assert_eq!(f.read("a.md"), None);
        let undone = f.last();
        f.undo(&undone);
        assert_eq!(f.read("a.md").as_deref(), Some("one\n"));

        let edited = f.edit("a.md", "two\n");
        f.undo(&edited);
        assert_eq!(f.read("a.md").as_deref(), Some("one\n"));
        let undone = f.last();
        f.undo(&undone);
        assert_eq!(f.read("a.md").as_deref(), Some("two\n"));

        let renamed = f.rename("a.md", "x/b.md");
        f.undo(&renamed);
        assert_eq!(f.read("a.md").as_deref(), Some("two\n"));
        assert!(!f.dir.path().join("x").exists());

        let trashed = f.trash("a.md");
        f.undo(&trashed);
        assert_eq!(f.read("a.md").as_deref(), Some("two\n"));
        let outside = f.outside("a.md", "three\n");
        f.undo(&outside);
        assert_eq!(f.read("a.md").as_deref(), Some("two\n"));

        let last = f.last();
        let record = f.session.turn(&last).unwrap();
        assert_eq!(record.reverts, Some(outside.clone()));
        assert_eq!(f.session.turn(&outside).unwrap().state, TurnState::Reverted);
        assert!(matches!(f.session.plan_revert(&outside), Err(SessionError::NotRevertible(_))));
        f.check_records();
    }

    #[test]
    fn a_move_with_edits_is_reverted_whole() {
        let mut f = Fixture::new();
        f.create("a.md", "[[a]]");
        f.create("b.md", "[[a]]");
        let edit = |name: &str| Edit {
            path: path(name),
            expected: ContentHash::of(b"[[a]]"),
            content: "[[x]]".into(),
        };
        let edits = [edit("a.md"), edit("b.md")];
        f.session.move_entry(&path("a.md"), &path("f/x.md"), &edits).unwrap();
        let turn = f.last();
        f.undo(&turn);
        let expected = [("a.md", "[[a]]"), ("b.md", "[[a]]")];
        assert_eq!(f.disk(), expected.map(|(n, t)| (n.to_owned(), t.to_owned())).into());
        f.check_records();
    }

    #[test]
    fn later_edits_elsewhere_are_kept_even_after_a_move() {
        let mut f = Fixture::new();
        f.create("a.md", "1\n2\n3\n4\n5\n");
        let turn = f.edit("a.md", "1\nTWO\n3\n4\n5\n");
        f.edit("a.md", "1\nTWO\n3\n4\nFIVE\n");
        f.rename("a.md", "b.md");
        f.undo(&turn);
        assert_eq!(f.read("b.md").as_deref(), Some("1\n2\n3\n4\nFIVE\n"));
        f.check_records();
    }

    #[test]
    fn the_user_chooses_when_the_same_lines_changed() {
        for (choice, expected) in [
            (Resolution::Keep, "later\n"),
            (Resolution::Earlier, "first\n"),
            (Resolution::Text("both\n".into()), "both\n"),
        ] {
            let mut f = Fixture::new();
            f.create("a.md", "first\n");
            let turn = f.edit("a.md", "turn\n");
            f.edit("a.md", "later\n");
            assert_eq!(f.conflicts(&turn), [Conflict::Edited]);
            let plan = f.session.plan_revert(&turn).unwrap();
            let seen: Vec<_> = plan.files.iter().map(|f| (f.path.clone(), f.current)).collect();
            let error = f.session.revert(&turn, &seen, &BTreeMap::new()).unwrap_err();
            assert!(matches!(error, SessionError::Unresolved(_)));
            f.revert(&turn, &choice).unwrap();
            assert_eq!(f.read("a.md").as_deref(), Some(expected));
            f.check_records();
        }
    }

    #[test]
    fn files_that_came_or_went_since_are_conflicts() {
        let mut f = Fixture::new();
        let created = f.create("a.md", "one\n");
        let edited = f.edit("a.md", "two\n");
        assert_eq!(f.conflicts(&created), [Conflict::EditedSinceCreated]);
        let trashed = f.trash("a.md");
        assert_eq!(f.conflicts(&edited), [Conflict::Deleted]);
        f.create("a.md", "another\n");
        assert_eq!(f.conflicts(&trashed), [Conflict::Replaced]);
        f.revert(&trashed, &Resolution::Earlier).unwrap();
        assert_eq!(f.read("a.md").as_deref(), Some("two\n"));
        f.check_records();
    }

    #[test]
    fn another_file_with_the_same_name_is_left_alone() {
        let mut f = Fixture::new();
        let created = f.create("a.md", "one\n");
        let edited = f.edit("a.md", "two\n");
        f.trash("a.md");
        let renamed = {
            f.create("b.md", "b\n");
            f.rename("b.md", "c.md")
        };
        f.trash("c.md");
        f.create("a.md", "another\n");
        f.create("b.md", "another\n");
        assert_eq!(f.conflicts(&renamed), [Conflict::Deleted]);
        f.revert(&renamed, &Resolution::Earlier).unwrap();
        assert_eq!(f.read("c.md").as_deref(), Some("b\n"));
        let plan = f.session.plan_revert(&created).unwrap();
        assert_eq!(plan.files[0].step, RevertStep::Nothing);
        f.undo(&created);
        assert_eq!(f.conflicts(&edited), [Conflict::Replaced]);
        f.revert(&edited, &Resolution::Keep).unwrap();
        for name in ["a.md", "b.md"] {
            assert_eq!(f.read(name).as_deref(), Some("another\n"));
        }
        f.check_records();
    }

    #[test]
    fn two_files_that_became_one_are_not_reverted_without_asking() {
        let mut f = Fixture::new();
        f.create("a.md", "first\n");
        f.create("f/b.md", "second\n");
        fs::rename(f.dir.path().join("f/b.md"), f.dir.path().join("a.md")).unwrap();
        f.session.sync().unwrap();
        let turn = f.last();
        f.rename("a.md", "f/b.md");
        assert_eq!(f.conflicts(&turn), [Conflict::Edited]);
        f.revert(&turn, &Resolution::Keep).unwrap();
        assert_eq!(f.read("f/b.md").as_deref(), Some("second\n"));
        f.check_records();
    }

    #[test]
    fn a_name_that_is_taken_is_not_taken_back() {
        let mut f = Fixture::new();
        f.create("a.md", "mine");
        let turn = f.rename("a.md", "b.md");
        f.create("a.md", "other");
        assert!(f.session.plan_revert(&turn).unwrap().files[0].name_taken);
        f.undo(&turn);
        assert_eq!(f.read("a.md").as_deref(), Some("other"));
        assert_eq!(f.read("b.md").as_deref(), Some("mine"));
    }

    #[test]
    fn a_file_can_return_to_where_the_turn_put_another() {
        let mut f = Fixture::new();
        f.create("a.md", "old");
        fs::rename(f.dir.path().join("a.md"), f.dir.path().join("b.md")).unwrap();
        fs::write(f.dir.path().join("a.md"), "new").unwrap();
        fs::write(f.dir.path().join("c.md"), "new too").unwrap();
        f.session.sync().unwrap();
        let turn = f.last();
        f.revert(&turn, &Resolution::Earlier).unwrap();
        assert_eq!(f.disk(), [("a.md".to_owned(), "old".to_owned())].into());
        f.check_records();
    }

    #[test]
    fn a_plan_that_no_longer_holds_is_refused() {
        let mut f = Fixture::new();
        let turn = f.create("a.md", "one");
        let plan = f.session.plan_revert(&turn).unwrap();
        fs::write(f.dir.path().join("a.md"), "precious").unwrap();
        let seen: Vec<_> = plan.files.iter().map(|f| (f.path.clone(), f.current)).collect();
        let error = f.session.revert(&turn, &seen, &BTreeMap::new()).unwrap_err();
        assert!(matches!(error, SessionError::Vault(VaultError::Stale(_))));
        assert_eq!(f.read("a.md").as_deref(), Some("precious"));
    }

    #[test]
    fn without_the_earlier_version_the_file_is_left_alone() {
        let mut f = Fixture::new();
        f.create("a.md", "one");
        let turn = f.edit("a.md", "two");
        fs::remove_dir_all(f.dir.path().join(".nomoji/history")).unwrap();
        let plan = f.session.plan_revert(&turn).unwrap();
        assert_eq!(plan.files[0].step, RevertStep::Unavailable);
        for id in ["", "../../x", "01ARZ3NDEKTSV4RRFFQ69G5FAV"] {
            assert!(matches!(f.session.turn(id), Err(SessionError::NoSuchTurn(_))), "{id}");
        }
    }

    #[test]
    fn a_notes_history_follows_it_through_moves() {
        let mut f = Fixture::new();
        f.create("b.md", "another, earlier");
        f.trash("b.md");
        let first = f.create("a.md", "1");
        let second = f.rename("a.md", "b.md");
        f.create("c.md", "unrelated");
        let third = f.edit("b.md", "2");
        let found = f.session.turns_of(&path("b.md")).unwrap();
        let ids: Vec<_> = found.into_iter().map(|record| record.turn).collect();
        assert_eq!(ids, [third, second, first]);
        // Read from disk instead.
        f.session.history = None;
        assert_eq!(f.session.turns_of(&path("b.md")).unwrap().len(), 3);
    }

    #[test]
    fn a_revert_that_is_cut_short_can_be_finished() {
        let expected: BTreeMap<_, _> =
            [("a.md", "[[a]]"), ("b.md", "[[a]]")].map(|(n, t)| (n.into(), t.into())).into();
        let mut finished = false;
        for writes in 0.. {
            let mut f = Fixture::new();
            f.create("a.md", "[[a]]");
            f.create("b.md", "[[a]]");
            // A turn that moves and edits one file, edits another, and creates two.
            let at = |name: &str| f.dir.path().join(name);
            fs::rename(at("a.md"), at("x.md")).unwrap();
            for (name, text) in [("b.md", "[[x]]"), ("a.md", "new"), ("c.md", "new too")] {
                fs::write(at(name), text).unwrap();
            }
            f.session.sync().unwrap();
            let turn = f.last();

            f.session.writes_before_crash = Some(writes);
            let session = std::panic::AssertUnwindSafe(&mut f);
            let revert = move || { session }.0.revert(&turn, &Resolution::Earlier).unwrap();
            finished = std::panic::catch_unwind(revert).is_ok();
            let Fixture { dir, session } = f;
            drop(session);
            let session = Session::open_with_trash(dir.path(), remove).unwrap();
            let mut f = Fixture { dir, session };
            f.check_records();
            if finished {
                assert_eq!(f.disk(), expected);
                break;
            }
            let outside = |record: &&TurnRecord| record.actor == crate::Actor::External;
            let turns = f.session.turns().unwrap();
            assert_eq!(turns.values().filter(outside).count(), 1, "{writes}: {turns:#?}");
            let turn = turns.values().find(outside).unwrap().clone();
            if turn.state == TurnState::Completed {
                f.revert(&turn.turn, &Resolution::Earlier).unwrap();
            }
            assert_eq!(f.disk(), expected, "{writes}");
            f.check_records();
        }
        assert!(finished);
    }

    #[derive(Debug, Clone)]
    enum Step {
        Create(usize),
        Insert(usize, usize, bool),
        Delete(usize, usize, bool),
        Move(usize, usize),
        Trash(usize),
        OutsideMove(usize, usize),
        AgentStart,
        AgentCreate(usize),
        AgentInsert(usize, usize),
        AgentMove(usize, usize),
        AgentDelete(usize),
        AgentEnd,
    }

    const NAMES: [&str; 4] = ["a.md", "b.md", "f/a.md", "f/b.md"];

    fn step() -> impl Strategy<Value = Step> {
        let name = || 0..NAMES.len();
        prop_oneof![
            3 => name().prop_map(Step::Create),
            6 => (name(), 0..6usize, any::<bool>()).prop_map(|(n, at, out)| Step::Insert(n, at, out)),
            2 => (name(), 0..6usize, any::<bool>()).prop_map(|(n, at, out)| Step::Delete(n, at, out)),
            2 => (name(), name()).prop_map(|(a, b)| Step::Move(a, b)),
            1 => name().prop_map(Step::Trash),
            1 => (name(), name()).prop_map(|(a, b)| Step::OutsideMove(a, b)),
            2 => Just(Step::AgentStart),
            2 => name().prop_map(Step::AgentCreate),
            3 => (name(), 0..6usize).prop_map(|(n, at)| Step::AgentInsert(n, at)),
            1 => (name(), name()).prop_map(|(a, b)| Step::AgentMove(a, b)),
            1 => name().prop_map(Step::AgentDelete),
            1 => Just(Step::AgentEnd),
        ]
    }

    impl Fixture {
        /// Does a step, if it makes sense. Every line added is unique to it.
        fn run(&mut self, number: usize, step: &Step) {
            let edited = |text: &str| -> String {
                let mut lines: Vec<String> = text.split_inclusive('\n').map(Into::into).collect();
                match step {
                    Step::Insert(_, at, _) | Step::AgentInsert(_, at) => {
                        lines.insert((*at).min(lines.len()), format!("step {number}\n"));
                    }
                    Step::Delete(_, at, _) if *at < lines.len() => drop(lines.remove(*at)),
                    _ => {}
                }
                lines.concat()
            };
            let text = format!("step {number} a\nstep {number} b\nstep {number} c\n");
            let agent = self.session.active_turns().next().map(|record| record.turn.clone());
            let agent_write = match *step {
                Step::AgentCreate(n) => {
                    Some(AgentWrite::Create { path: path(NAMES[n]), content: text.clone() })
                }
                Step::AgentInsert(n, _) => self.read(NAMES[n]).map(|text| {
                    let expected = ContentHash::of(text.as_bytes());
                    AgentWrite::Edit(Edit {
                        path: path(NAMES[n]),
                        expected,
                        content: edited(&text),
                    })
                }),
                Step::AgentMove(a, b) => Some(AgentWrite::Move {
                    from: path(NAMES[a]),
                    to: path(NAMES[b]),
                    links: Vec::new(),
                }),
                Step::AgentDelete(n) => Some(AgentWrite::Delete { path: path(NAMES[n]) }),
                _ => None,
            };
            if let (Some(turn), Some(write)) = (&agent, agent_write) {
                let _ = self.session.write_as(turn, &write);
                return;
            }
            match *step {
                Step::AgentStart if agent.is_none() => {
                    let request = TurnRequest {
                        gates: crate::Gates::NONE,
                        actor: crate::Actor::Agent("a".into()),
                        read: Vec::new(),
                        write: vec![Glob::new("**").unwrap()],
                        intent: String::new(),
                        budget: Budget {
                            files: 99,
                            bytes: 9999,
                            time: jiff::SignedDuration::MAX,
                            tokens: None,
                        },
                        replies_to: None,
                    };
                    self.session.request_turn(request, false).unwrap();
                }
                Step::AgentEnd => {
                    if let Some(turn) = agent {
                        self.session.abandon_turn(&turn, "").unwrap();
                    }
                }
                Step::Create(n) => {
                    let _ = self.session.create_note(&path(NAMES[n]), &text);
                }
                Step::Insert(n, _, outside) | Step::Delete(n, _, outside) => {
                    let Some(text) = self.read(NAMES[n]) else { return };
                    if outside {
                        fs::write(self.dir.path().join(NAMES[n]), edited(&text)).unwrap();
                        self.session.sync().unwrap();
                    } else {
                        self.edit(NAMES[n], &edited(&text));
                    }
                }
                Step::Move(a, b) => {
                    let _ = self.session.move_entry(&path(NAMES[a]), &path(NAMES[b]), &[]);
                }
                Step::Trash(n) => {
                    let _ = self.session.trash_entry(&path(NAMES[n]));
                }
                Step::OutsideMove(a, b) => {
                    let at = |n: usize| self.dir.path().join(NAMES[n]);
                    let _ = fs::rename(at(a), at(b));
                    self.session.sync().unwrap();
                }
                _ => {}
            }
        }

        /// Runs the steps. Returns the turn that each belongs to.
        fn run_all(&mut self, steps: &[Step]) -> BTreeMap<usize, String> {
            let mut owners = BTreeMap::new();
            let mut known = BTreeSet::new();
            for (number, step) in steps.iter().enumerate() {
                let agent = self.session.active_turns().next().map(|record| record.turn.clone());
                self.run(number, step);
                for turn in self.session.turns().unwrap().keys() {
                    if known.insert(turn.clone()) {
                        owners.insert(number, turn.clone());
                    }
                }
                let by_agent = matches!(step, Step::AgentCreate(_) | Step::AgentInsert(..));
                if let Some(turn) = agent.filter(|_| by_agent) {
                    owners.insert(number, turn);
                }
            }
            self.run(steps.len(), &Step::AgentEnd);
            owners
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]

        /// Reverting turns in any order loses nothing that other turns wrote.
        #[test]
        fn reverting_any_turns_loses_nothing_from_the_others(
            steps in prop::collection::vec(step(), 1..24),
            chosen in prop::collection::vec((any::<prop::sample::Index>(), any::<bool>()), 1..10),
        ) {
            let mut f = Fixture::new();
            let owners = f.run_all(&steps);
            let ids: Vec<_> = f.session.turns().unwrap().keys().cloned().collect();
            prop_assume!(!ids.is_empty());
            let lines = |f: &Fixture| -> BTreeSet<String> {
                f.disk().values().flat_map(|text| text.lines().map(Into::into).collect::<Vec<_>>()).collect()
            };
            let before = lines(&f);
            let mut reverted = BTreeSet::new();
            let mut declined = BTreeSet::new();
            for (index, keep) in chosen {
                let turn = index.get(&ids);
                if !reverted.insert(turn) {
                    continue;
                }
                let plan = f.session.plan_revert(turn).unwrap();
                let seen: Vec<_> = plan.files.iter().map(|f| (f.path.clone(), f.current)).collect();
                let mut choices = BTreeMap::new();
                for file in plan.files {
                    if let RevertStep::Conflict { chunks, earlier, .. } = file.step {
                        if chunks.is_empty() {
                            // The user declines to have this back. It stays in the history.
                            let text = String::from_utf8(earlier.unwrap_or_default()).unwrap();
                            declined.extend(text.lines().map(str::to_owned));
                        }
                        let mine = |chunk: &Chunk| match chunk {
                            Chunk::Merged(text) => text.clone(),
                            Chunk::Conflict { ours, .. } => ours.clone(),
                        };
                        let text: String = chunks.iter().map(mine).collect();
                        let keep = keep || chunks.is_empty();
                        let choice = if keep { Resolution::Keep } else { Resolution::Text(text) };
                        choices.insert(file.path, choice);
                    }
                }
                f.session.revert(turn, &seen, &choices).unwrap();
            }
            let after = lines(&f);
            for line in before.difference(&declined) {
                let number: usize = line.split(' ').nth(1).unwrap().parse().unwrap();
                let owner = &owners[&number];
                prop_assert!(reverted.contains(owner) || after.contains(line), "lost {}", line);
            }
            f.session.sync().unwrap();
            f.check_records();
        }

        /// Reverting everything, newest first, leaves nothing.
        #[test]
        fn reverting_everything_restores_the_start(steps in prop::collection::vec(step(), 1..24)) {
            let mut f = Fixture::new();
            f.run_all(&steps);
            let ids: Vec<_> = f.session.turns().unwrap().keys().cloned().collect();
            for id in ids.iter().rev() {
                f.undo(id);
            }
            prop_assert_eq!(f.disk(), BTreeMap::new());
            f.check_records();
        }
    }
}
