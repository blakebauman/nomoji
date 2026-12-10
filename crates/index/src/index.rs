use std::collections::{BTreeMap, BTreeSet, HashMap};

use nomoji_markdown::{Link, Note};
use nomoji_vault::{Entry, EntryKind, Vault, VaultError, VaultPath};
use thiserror::Error;

use crate::files::Files;
use crate::query::Search;

#[derive(Debug, Error)]
pub enum IndexError {
    #[error(transparent)]
    Vault(#[from] VaultError),
    #[error("the search index failed: {0}")]
    Search(#[from] tantivy::TantivyError),
}

/// What is known about every file in a vault. It is all in memory.
pub struct Index {
    pub(crate) vault: Vault,
    pub(crate) files: Files,
    pub(crate) notes: HashMap<VaultPath, Indexed>,
    /// By [`Indexed::id`].
    pub(crate) by_id: HashMap<u64, VaultPath>,
    /// The notes with a link that uses a name: see [`link_name`].
    pub(crate) by_link_name: HashMap<String, BTreeSet<VaultPath>>,
    pub(crate) search: Search,
    next_id: u64,
}

pub(crate) struct Indexed {
    /// Identifies this version of the note in the search index.
    pub id: u64,
    pub links: Vec<Link>,
    pub tags: Vec<String>,
}

impl Index {
    /// Reads the whole vault. Fails with [`VaultError::Cancelled`] once `keep_going` returns
    /// false.
    pub fn build(vault: &Vault, keep_going: &dyn Fn() -> bool) -> Result<Self, IndexError> {
        let mut index = Self {
            vault: vault.clone(),
            files: Files::default(),
            notes: HashMap::new(),
            by_id: HashMap::new(),
            by_link_name: HashMap::new(),
            search: Search::new()?,
            next_id: 0,
        };
        for entry in vault.scan_with(&mut |_| keep_going())?.entries {
            if !keep_going() {
                return Err(VaultError::Cancelled.into());
            }
            index.add(entry)?;
        }
        index.search.commit()?;
        Ok(index)
    }

    /// Reads files that may have been created, changed or removed.
    pub fn update(&mut self, paths: &BTreeSet<VaultPath>) -> Result<(), IndexError> {
        for path in paths {
            self.remove(path);
        }
        for path in paths {
            if let Some(entry) = self.vault.find(path) {
                self.add(entry)?;
            }
        }
        self.search.commit()?;
        Ok(())
    }

    fn add(&mut self, entry: Entry) -> Result<(), IndexError> {
        if entry.kind != EntryKind::File {
            return Ok(());
        }
        let path = entry.path;
        self.files.insert(path.clone());
        // Reading one that is only in cloud storage would download it.
        if !path.is_note() || entry.online_only {
            return Ok(());
        }
        let Some(text) = self.read(&path) else { return Ok(()) };
        let Note { links, tags, .. } = Note::parse(&text);
        for link in links.iter().filter(|link| !link.target.is_empty()) {
            let name = link_name(&link.target);
            self.by_link_name.entry(name).or_default().insert(path.clone());
        }
        let id = self.next_id;
        self.next_id += 1;
        self.search.add(id, path.title(), &text)?;
        self.by_id.insert(id, path.clone());
        self.notes.insert(path, Indexed { id, links, tags });
        Ok(())
    }

    fn remove(&mut self, path: &VaultPath) {
        self.files.remove(path);
        let Some(note) = self.notes.remove(path) else { return };
        self.search.remove(note.id);
        self.by_id.remove(&note.id);
        for link in &note.links {
            let name = link_name(&link.target);
            if let Some(notes) = self.by_link_name.get_mut(&name) {
                notes.remove(path);
                if notes.is_empty() {
                    self.by_link_name.remove(&name);
                }
            }
        }
    }

    /// A note's text. `None` if it is gone, or is not text.
    pub(crate) fn read(&self, path: &VaultPath) -> Option<String> {
        String::from_utf8(self.vault.read(path).ok()?).ok()
    }

    /// Every note.
    pub fn notes(&self) -> impl Iterator<Item = &VaultPath> {
        self.notes.keys()
    }

    /// Every tag, with how many notes have it.
    pub fn tags(&self) -> Vec<(String, usize)> {
        self.tags_within(&|_| true)
    }

    /// The tags of the notes that `include` picks, with how many of those have each.
    pub fn tags_within(&self, include: &dyn Fn(&VaultPath) -> bool) -> Vec<(String, usize)> {
        let mut found: BTreeMap<String, (&str, usize)> = BTreeMap::new();
        for tag in
            self.notes.iter().filter(|(path, _)| include(path)).flat_map(|(_, note)| &note.tags)
        {
            let (spelling, count) = found.entry(tag.to_lowercase()).or_insert((tag, 0));
            // Not whichever comes first, which would change from one run to the next.
            *spelling = (*spelling).min(tag);
            *count += 1;
        }
        found.into_values().map(|(tag, count)| (tag.to_owned(), count)).collect()
    }
}

/// What a link calls the file it leads to, ignoring folders and case.
pub(crate) fn link_name(target: &str) -> String {
    let name = target.rsplit('/').next().unwrap_or(target).to_lowercase();
    match name.strip_suffix(".md") {
        Some(title) if !title.is_empty() => title.to_owned(),
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn path(raw: &str) -> VaultPath {
        VaultPath::new(raw).unwrap()
    }

    fn tags(index: &Index) -> Vec<String> {
        index.tags().into_iter().map(|(tag, count)| format!("{tag} {count}")).collect()
    }

    #[test]
    fn updates_match_building_again() {
        let dir = tempfile::tempdir().unwrap();
        let write = |name: &str, text: &str| fs::write(dir.path().join(name), text).unwrap();
        write("a.md", "#one [[b]] text");
        write("b.md", "#One #two");
        write("bad.md", "ok");
        fs::write(dir.path().join("bad.md"), b"\xff #three").unwrap();
        let vault = Vault::open(dir.path()).unwrap();
        let mut index = Index::build(&vault, &|| true).unwrap();
        assert_eq!(tags(&index), ["One 2", "two 1"]);
        assert_eq!(index.backlink_counts(&path("b.md")), [(path("a.md"), 1)]);

        write("a.md", "#four [[c]] changed");
        fs::rename(dir.path().join("b.md"), dir.path().join("c.md")).unwrap();
        write("pic.png", "");
        let changed = ["a.md", "b.md", "c.md", "pic.png", "never.md"].map(path);
        index.update(&changed.into_iter().collect()).unwrap();
        assert_eq!(tags(&index), ["four 1", "One 1", "two 1"]);
        assert_eq!(index.backlink_counts(&path("c.md")), [(path("a.md"), 1)]);
        assert_eq!(index.search("text", 9).unwrap().total, 0);
        assert_eq!(index.search("changed", 9).unwrap().total, 1);
        let (files, again) = (&index.files, Index::build(&vault, &|| true).unwrap().files);
        let all = |files: &Files| files.iter().cloned().collect::<BTreeSet<_>>();
        assert_eq!(all(files), all(&again));
    }

    #[test]
    fn changing_only_the_case_of_a_name_leaves_one_note() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "word").unwrap();
        let mut index = Index::build(&Vault::open(dir.path()).unwrap(), &|| true).unwrap();
        fs::rename(dir.path().join("a.md"), dir.path().join("A.md")).unwrap();
        index.update(&["a.md", "A.md"].map(path).into_iter().collect()).unwrap();
        let found = index.search("word", 9).unwrap().notes;
        assert_eq!(found.iter().map(|note| note.path.as_str()).collect::<Vec<_>>(), ["A.md"]);
    }

    #[test]
    fn building_can_be_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.md"), "").unwrap();
        let result = Index::build(&Vault::open(dir.path()).unwrap(), &|| false);
        assert!(matches!(result, Err(IndexError::Vault(VaultError::Cancelled))));
    }
}
