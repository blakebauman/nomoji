use std::collections::{BTreeSet, HashMap};

use nomoji_markdown::LinkKind;
use nomoji_vault::VaultPath;

/// Every file in the vault, and which one a link leads to.
#[derive(Debug, Default, Clone)]
pub struct Files {
    /// By lowercase name.
    by_name: HashMap<String, BTreeSet<VaultPath>>,
}

impl Files {
    pub fn insert(&mut self, path: VaultPath) {
        self.by_name.entry(path.name().to_lowercase()).or_default().insert(path);
    }

    pub fn remove(&mut self, path: &VaultPath) {
        let name = path.name().to_lowercase();
        if let Some(paths) = self.by_name.get_mut(&name) {
            paths.remove(path);
            if paths.is_empty() {
                self.by_name.remove(&name);
            }
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = &VaultPath> {
        self.by_name.values().flatten()
    }

    /// The file that a link in the note `from` leads to.
    pub fn resolve(&self, kind: LinkKind, target: &str, from: &VaultPath) -> Option<&VaultPath> {
        let relative = target.starts_with("./") || target.starts_with("../");
        if (relative || kind == LinkKind::Markdown)
            && let Some(path) = join(from.folder(), target)
            && let Some(found) = self.exact(&path)
        {
            return Some(found);
        }
        if relative {
            return None;
        }
        match target.strip_prefix('/') {
            Some(path) => self.exact(path),
            None => self.exact(target).or_else(|| self.ending_with(target, from)),
        }
    }

    fn exact(&self, path: &str) -> Option<&VaultPath> {
        self.named(path, |found, wanted| found == wanted).min_by_key(|(_, rank)| *rank).map(first)
    }

    fn ending_with(&self, path: &str, from: &VaultPath) -> Option<&VaultPath> {
        let ends = |found: &str, wanted: &str| {
            found.strip_suffix(wanted).is_some_and(|rest| rest.is_empty() || rest.ends_with('/'))
        };
        let folder = from.folder();
        let near = |path: &VaultPath| {
            folder.is_empty()
                || path.as_str().strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
        };
        self.named(path, ends)
            .min_by_key(|(found, rank)| (!near(found), found.as_str().len(), *rank, found.as_str()))
            .map(first)
    }

    /// Files with the same name as `path`, or that and `.md`, whose paths match it ignoring case.
    /// Each has a rank, with the best spelling lowest.
    fn named(
        &self,
        path: &str,
        matches: impl Fn(&str, &str) -> bool + Copy,
    ) -> impl Iterator<Item = (&VaultPath, u8)> {
        let path = path.to_owned();
        [(path.clone(), 0), (format!("{path}.md"), 2)].into_iter().flat_map(move |(path, rank)| {
            let lower = path.to_lowercase();
            let name = lower.rsplit('/').next().unwrap_or(&lower);
            let found = self.by_name.get(name).into_iter().flatten();
            found
                .filter(move |found| matches(&found.as_str().to_lowercase(), &lower))
                .map(move |found| (found, rank + u8::from(!matches(found.as_str(), &path))))
        })
    }
}

fn first<A, B>((first, _): (A, B)) -> A {
    first
}

/// Follows `path` from `folder`. `None` if it leaves the vault.
fn join(folder: &str, path: &str) -> Option<String> {
    let mut parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(raw: &str) -> VaultPath {
        VaultPath::new(raw).unwrap()
    }

    fn resolve(files: &[&str], kind: LinkKind, target: &str, from: &str) -> Option<String> {
        let mut all = Files::default();
        files.iter().for_each(|file| all.insert(path(file)));
        all.resolve(kind, target, &path(from)).map(ToString::to_string)
    }

    #[test]
    fn resolves_wikilinks() {
        let files = ["a/Note.md", "b/Note.md", "b/c/Deep.md", "pic.png", "x/pic.png", "v1.2.md"];
        for (target, from, expected) in [
            ("note", "b/x.md", Some("b/Note.md")),
            ("Note", "x.md", Some("a/Note.md")),
            ("Note", "z/x.md", Some("a/Note.md")),
            ("b/note", "a/x.md", Some("b/Note.md")),
            ("c/Deep", "x.md", Some("b/c/Deep.md")),
            ("Deep.md", "x.md", Some("b/c/Deep.md")),
            ("eep", "x.md", None),
            ("pic.png", "y.md", Some("pic.png")),
            // An exact path wins over a nearer file.
            ("pic.png", "x/y.md", Some("pic.png")),
            ("v1.2", "y.md", Some("v1.2.md")),
            ("../Note", "b/c/x.md", Some("b/Note.md")),
            ("./Deep", "b/c/x.md", Some("b/c/Deep.md")),
            ("./Deep", "b/x.md", None),
            ("/b/Note", "a/x.md", Some("b/Note.md")),
            ("/Note", "a/x.md", None),
            ("../../../Note", "b/c/x.md", None),
        ] {
            let found = resolve(&files, LinkKind::Wiki, target, from);
            assert_eq!(found.as_deref(), expected, "{target} from {from}");
        }
    }

    #[test]
    fn markdown_links_try_the_folder_first() {
        let files = ["Note.md", "a/Note.md"];
        let found = resolve(&files, LinkKind::Markdown, "Note.md", "a/x.md");
        assert_eq!(found.as_deref(), Some("a/Note.md"));
        let found = resolve(&files, LinkKind::Wiki, "Note.md", "a/x.md");
        assert_eq!(found.as_deref(), Some("Note.md"));
    }

    #[test]
    fn prefers_the_same_case() {
        let files = ["b/NOTE.md", "b/Note.md"];
        assert_eq!(resolve(&files, LinkKind::Wiki, "Note", "x.md").as_deref(), Some("b/Note.md"));
        assert_eq!(resolve(&files, LinkKind::Wiki, "b/NOTE", "x.md").as_deref(), Some("b/NOTE.md"));
    }
}
