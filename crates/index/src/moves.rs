use std::collections::HashMap;

use nomoji_markdown::{Link, LinkKind, Note};
use nomoji_vault::{ContentHash, VaultPath};

use crate::files::Files;
use crate::graph::follow;
use crate::index::Index;

/// The changes that keep links working when files move.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MovePlan {
    /// How many links change.
    pub links: usize,
    pub edits: Vec<LinkEdit>,
}

/// A note with links to change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkEdit {
    /// Where the note is before the move.
    pub path: VaultPath,
    /// What it must hold for `content` to be right.
    pub expected: ContentHash,
    pub content: String,
}

impl Index {
    /// The links to change when the file or folder `from` moves to `to`.
    pub fn plan_move(&self, from: &VaultPath, to: &VaultPath) -> MovePlan {
        let mut moves = HashMap::new();
        for file in self.files.iter() {
            let Some(rest) = file.as_str().strip_prefix(from.as_str()) else { continue };
            if (rest.is_empty() || rest.starts_with('/'))
                && let Ok(target) = VaultPath::new(&format!("{to}{rest}"))
            {
                moves.insert(file.clone(), target);
            }
        }
        let mut after = self.files.clone();
        moves.keys().for_each(|file| after.remove(file));
        moves.values().for_each(|file| after.insert(file.clone()));
        let rewriter = Rewriter { before: &self.files, after: &after, moves: &moves };

        let mut plan = MovePlan::default();
        for (path, note) in &self.notes {
            if !note.links.iter().any(|link| rewriter.breaks(link, path).is_some()) {
                continue;
            }
            // The index may be out of date.
            let Some(text) = self.read(path) else { continue };
            let mut changes: Vec<_> = Note::parse(&text)
                .links
                .iter()
                .filter_map(|link| Some((link.target_range.clone(), rewriter.rewrite(link, path)?)))
                .collect();
            plan.links += changes.len();
            // Links can share one definition.
            changes.sort_by_key(|(range, _)| range.start);
            changes.dedup_by_key(|(range, _)| range.start);
            let mut content = text.clone();
            for (range, target) in changes.iter().rev() {
                content.replace_range(range.clone(), target);
            }
            if content != text {
                let expected = ContentHash::of(text.as_bytes());
                plan.edits.push(LinkEdit { path: path.clone(), expected, content });
            }
        }
        plan.edits.sort_by(|a, b| a.path.cmp(&b.path));
        plan
    }
}

struct Rewriter<'a> {
    before: &'a Files,
    after: &'a Files,
    moves: &'a HashMap<VaultPath, VaultPath>,
}

impl Rewriter<'_> {
    fn moved<'a>(&'a self, path: &'a VaultPath) -> &'a VaultPath {
        self.moves.get(path).unwrap_or(path)
    }

    /// Where a link in the note `from` should lead after the move, if it would not.
    fn breaks<'a>(&'a self, link: &Link, from: &'a VaultPath) -> Option<&'a VaultPath> {
        if link.target.is_empty() {
            return None;
        }
        let wanted = self.moved(follow(self.before, link, from)?);
        (follow(self.after, link, self.moved(from)) != Some(wanted)).then_some(wanted)
    }

    /// The new target for a link in the note `from`, as it should be written. `None` if it needs
    /// no change, or cannot lead where it should.
    fn rewrite(&self, link: &Link, from: &VaultPath) -> Option<String> {
        let wanted = self.breaks(link, from)?;
        let extension = link.target.to_lowercase().ends_with(".md");
        let written = |path: &str| match path.len().checked_sub(3) {
            Some(end) if wanted.is_note() && !extension => path[..end].to_owned(),
            _ => path.to_owned(),
        };
        let here = self.moved(from);
        let works = |target: &String| self.after.resolve(link.kind, target, here) == Some(wanted);
        let name = written(wanted.name());
        let full = written(wanted.as_str());
        match link.kind {
            LinkKind::Wiki => {
                let name = (!link.target.contains('/')).then_some(name);
                let target = name.into_iter().chain([full]).find(works)?;
                (!target.contains(['[', ']', '|', '#'])).then_some(target)
            }
            LinkKind::Markdown => {
                let was_full = follow(self.before, link, from)
                    .is_some_and(|file| file.as_str().eq_ignore_ascii_case(&link.target));
                let near = relative(here.folder(), &full);
                let order = if was_full { [full, near] } else { [near, full] };
                Some(percent_encode(&order.into_iter().find(works)?))
            }
        }
    }
}

/// The way to `path` from `folder`.
fn relative(folder: &str, path: &str) -> String {
    let folder: Vec<_> = folder.split('/').filter(|part| !part.is_empty()).collect();
    let parts: Vec<_> = path.split('/').collect();
    let shared = folder.iter().zip(&parts).take_while(|(a, b)| a == b).count();
    let up = vec![".."; folder.len() - shared];
    up.into_iter().chain(parts[shared..].iter().copied()).collect::<Vec<_>>().join("/")
}

/// Escapes what would end a Markdown link's destination, or mean something else in it.
fn percent_encode(path: &str) -> String {
    let mut encoded = String::new();
    for letter in path.chars() {
        if letter.is_ascii_control() || " %#?()<>[]\\:".contains(letter) {
            encoded.push_str(&format!("%{:02X}", u32::from(letter)));
        } else {
            encoded.push(letter);
        }
    }
    encoded
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::fs;

    use nomoji_vault::Vault;
    use proptest::prelude::*;

    use super::*;

    type Notes = BTreeMap<String, String>;

    fn path(raw: &str) -> VaultPath {
        VaultPath::new(raw).unwrap()
    }

    fn vault(notes: &Notes) -> (tempfile::TempDir, Index) {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in notes {
            let file = dir.path().join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let index = Index::build(&Vault::open(dir.path()).unwrap(), &|| true).unwrap();
        (dir, index)
    }

    fn rebase(name: &str, from: &str, to: &str) -> String {
        match name.strip_prefix(from) {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{to}{rest}"),
            _ => name.to_owned(),
        }
    }

    /// The notes after moving `from` to `to` and changing the links.
    fn after_move(notes: &Notes, from: &str, to: &str) -> Notes {
        let (_dir, index) = vault(notes);
        let mut changed = notes.clone();
        for edit in index.plan_move(&path(from), &path(to)).edits {
            let name = edit.path.to_string();
            assert_eq!(edit.expected, ContentHash::of(changed[&name].as_bytes()));
            changed.insert(name, edit.content);
        }
        changed.into_iter().map(|(name, text)| (rebase(&name, from, to), text)).collect()
    }

    /// The text of `a.md`, wherever it is, after a move.
    fn rewritten(text: &str, others: &[&str], from: &str, to: &str) -> String {
        let mut notes: Notes =
            others.iter().map(|name| (name.to_string(), String::new())).collect();
        notes.insert("a.md".into(), text.into());
        after_move(&notes, from, to).remove(&rebase("a.md", from, to)).unwrap()
    }

    #[test]
    fn a_rename_changes_the_links_and_nothing_else_about_them() {
        let text = "\u{feff}é [[b]] [[B#H|x]] ![[b.md]]\r\n`[[b]]` [t](b.md#h \"b.md\") [r]\r\n\r\n[r]: <b.md>\r\n";
        assert_eq!(
            rewritten(text, &["b.md"], "b.md", "c d.md"),
            "\u{feff}é [[c d]] [[c d#H|x]] ![[c d.md]]\r\n`[[b]]` [t](c%20d.md#h \"b.md\") [r]\r\n\r\n[r]: <c%20d.md>\r\n"
        );
        assert_eq!(
            rewritten("---\nup: \"[[b]]\"\n---\n", &["b.md"], "b.md", "c.md"),
            "---\nup: \"[[c]]\"\n---\n"
        );
    }

    #[test]
    fn links_that_still_work_are_left_alone() {
        assert_eq!(rewritten("[[b]]", &["b.md"], "b.md", "x/b.md"), "[[b]]");
        assert_eq!(rewritten("[[b]] [[#h]]", &["b.md"], "a.md", "x/z.md"), "[[b]] [[#h]]");
        assert_eq!(rewritten("[[none]]", &["b.md"], "b.md", "c.md"), "[[none]]");
    }

    #[test]
    fn links_say_more_when_a_name_is_taken() {
        assert_eq!(rewritten("[[b]]", &["b.md", "c.md"], "b.md", "x/c.md"), "[[x/c]]");
        // Moving a file into the way of another link.
        assert_eq!(rewritten("[[c]]", &["b.md", "x/y/c.md"], "b.md", "c.md"), "[[x/y/c]]");
    }

    #[test]
    fn relative_links_follow_both_ends() {
        assert_eq!(rewritten("[t](x/b.md)", &["x/b.md"], "x", "y"), "[t](y/b.md)");
        assert_eq!(rewritten("[t](./x/b.md)", &["x/b.md"], "a.md", "x/a.md"), "[t](b.md)");
        assert_eq!(rewritten("![p](p.png)", &["p.png"], "a.md", "x/y/a.md"), "![p](p.png)");
        assert_eq!(rewritten("![p](./p.png)", &["p.png"], "a.md", "x/y/a.md"), "![p](../../p.png)");
    }

    #[test]
    fn names_that_links_cannot_hold_are_left_alone() {
        assert_eq!(rewritten("[[b]]", &["b.md"], "b.md", "c#d.md"), "[[b]]");
        assert_eq!(
            rewritten("[t](b.md)", &["b.md"], "b.md", "c#d (e).md"),
            "[t](c%23d%20%28e%29.md)"
        );
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]
        /// After a move, links that led somewhere still lead there.
        #[test]
        fn moves_keep_links_working(
            files in proptest::collection::btree_set("(x/|y/|x/y/)?[abC]", 1..8),
            links in proptest::collection::vec(
                (0..8usize, prop_oneof![
                    "\\[\\[(\\./|\\.\\./|/|x/|y/|x/y/)?[abcA](\\.md)?\\]\\]",
                    "\\[t\\]\\((\\./|\\.\\./|/|x/|y/|x/y/)?[abcA](\\.md)?\\)",
                ]),
                0..12,
            ),
            from in 0..8usize,
            to in "(x/|y/|x/y/|z/)?[abd]",
            folder in proptest::bool::ANY,
        ) {
            // Some disks ignore case.
            let lower: BTreeSet<_> = files.iter().map(|name| name.to_lowercase()).collect();
            prop_assume!(lower.len() == files.len());
            let names: Vec<_> = files.iter().map(|name| format!("{name}.md")).collect();
            let mut notes: Notes = names.iter().map(|name| (name.clone(), String::new())).collect();
            for (index, link) in links {
                let text = notes.get_mut(&names[index % names.len()]).unwrap();
                text.push_str(&format!("{link}\n"));
            }
            let moved = &names[from % names.len()];
            let (from, to) = match moved.split_once('/') {
                Some((top, _)) if folder => (top.to_owned(), format!("w/{}", to.replace('/', "-"))),
                _ => (moved.clone(), format!("{to}.md")),
            };
            prop_assume!(!notes.keys().any(|name| name.eq_ignore_ascii_case(&to)));
            let after = after_move(&notes, &from, &to);
            let (_before, old) = vault(&notes);
            let (_after, new) = vault(&after);
            for (name, text) in &notes {
                let here = rebase(name, &from, &to);
                let was = Note::parse(text).links;
                let is = Note::parse(&after[&here]).links;
                prop_assert_eq!(was.len(), is.len());
                for (was, is) in was.iter().zip(&is) {
                    if let Some(led) = follow(&old.files, was, &path(name)) {
                        let wanted = path(&rebase(led.as_str(), &from, &to));
                        let source = path(&here);
                        let leads = follow(&new.files, is, &source);
                        prop_assert_eq!(leads, Some(&wanted), "{:?} became {:?}", was, is);
                    }
                }
            }
        }
    }
}
