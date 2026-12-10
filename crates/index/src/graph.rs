use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;

use nomoji_markdown::{Link, LinkKind, Note};
use nomoji_vault::VaultPath;

use crate::files::Files;
use crate::index::{Index, IndexError, link_name};
use crate::text::{Mentions, Phrase, excerpts, tokens, words};

/// How many notes to show the text of.
const MAX_NOTES: usize = 100;
/// How many lines to show from each.
const MAX_LINES: usize = 10;

/// The other notes that refer to a note.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Backlinks {
    /// How many notes link to it. `linked` may hold fewer.
    pub linked_notes: usize,
    pub linked: Vec<Mentions>,
    /// Notes that use its name without a link.
    pub unlinked: Vec<Mentions>,
}

/// Where a link leads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    pub path: VaultPath,
    /// The line, counted from 0, if the link names part of the note.
    pub line: Option<usize>,
}

/// Every note, and how they link.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Graph {
    /// In order, with their tags.
    pub notes: Vec<(VaultPath, Vec<String>)>,
    /// What links lead to that does not exist, in order.
    pub missing: Vec<String>,
    /// Which are linked, in either direction. A number past the notes is one of `missing`.
    pub links: Vec<(usize, usize)>,
}

/// The file `link` leads to from the note `from`.
pub(crate) fn follow<'a>(
    files: &'a Files,
    link: &Link,
    from: &'a VaultPath,
) -> Option<&'a VaultPath> {
    if link.target.is_empty() { Some(from) } else { files.resolve(link.kind, &link.target, from) }
}

impl Index {
    pub fn graph(&self) -> Graph {
        let mut paths: Vec<_> = self.notes.keys().collect();
        paths.sort();
        let at: HashMap<_, _> =
            paths.iter().enumerate().map(|(number, path)| (*path, number)).collect();
        let mut missing: BTreeMap<String, (String, Vec<usize>)> = BTreeMap::new();
        let mut links = BTreeSet::new();
        let mut notes = Vec::with_capacity(paths.len());
        for (from, path) in paths.iter().enumerate() {
            let Some(note) = self.notes.get(*path) else { continue };
            notes.push(((*path).clone(), note.tags.clone()));
            for link in note.links.iter().filter(|link| !link.target.is_empty()) {
                match follow(&self.files, link, path) {
                    // An image isn't a note.
                    Some(to) => {
                        if let Some(&to) = at.get(to).filter(|to| **to != from) {
                            links.insert((from.min(to), from.max(to)));
                        }
                    }
                    None => {
                        let found = missing.entry(link_name(&link.target));
                        let name = || (link.target.clone(), Vec::new());
                        found.or_insert_with(name).1.push(from);
                    }
                }
            }
        }
        let mut names = Vec::new();
        for (name, from) in missing.into_values() {
            let to = notes.len() + names.len();
            names.push(name);
            links.extend(from.into_iter().map(|from| (from, to)));
        }
        Graph { notes, missing: names, links: links.into_iter().collect() }
    }

    /// How many links to `path` each other note has.
    pub fn backlink_counts(&self, path: &VaultPath) -> Vec<(VaultPath, usize)> {
        let mut found = Vec::new();
        for from in self.by_link_name.get(&link_name(path.as_str())).into_iter().flatten() {
            let Some(note) = self.notes.get(from).filter(|_| from != path) else { continue };
            let leads_here = |link: &&Link| follow(&self.files, link, from) == Some(path);
            let count = note.links.iter().filter(leads_here).count();
            if count > 0 {
                found.push((from.clone(), count));
            }
        }
        found
    }

    pub fn backlinks(&self, path: &VaultPath) -> Result<Backlinks, IndexError> {
        let counts = self.backlink_counts(path);
        let mut linked = Vec::new();
        for (from, _) in counts.iter().take(MAX_NOTES) {
            let Some(text) = self.read(from) else { continue };
            let ranges = Note::parse(&text)
                .links
                .into_iter()
                .filter(|link| follow(&self.files, link, from) == Some(path))
                .map(|link| link.range)
                .collect();
            let excerpts = excerpts(&text, ranges, MAX_LINES);
            linked.push(Mentions { path: from.clone(), excerpts });
        }

        let name = Phrase { words: words(path.title()), prefix: false };
        let mut unlinked = Vec::new();
        for id in self.search.mentions(&name)? {
            let Some(from) = self.by_id.get(&id).filter(|from| *from != path) else { continue };
            let Some(text) = self.read(from) else { continue };
            let links = Note::parse(&text).links;
            let in_link = |range: &Range<usize>| {
                links
                    .iter()
                    .any(|link| range.start < link.range.end && link.range.start < range.end)
            };
            let ranges: Vec<_> =
                name.find(&tokens(&text)).into_iter().filter(|range| !in_link(range)).collect();
            if !ranges.is_empty() {
                let excerpts = excerpts(&text, ranges, MAX_LINES);
                unlinked.push(Mentions { path: from.clone(), excerpts });
            }
        }
        unlinked.sort_by(|a, b| a.path.cmp(&b.path));
        unlinked.truncate(MAX_NOTES);
        Ok(Backlinks { linked_notes: counts.len(), linked, unlinked })
    }

    /// The links in a note, as written, and where each leads.
    pub fn outgoing(&self, path: &VaultPath) -> Vec<(String, Option<VaultPath>)> {
        let links = self.notes.get(path).into_iter().flat_map(|note| &note.links);
        let links = links.filter(|link| !link.target.is_empty());
        let leads = |link: &Link| follow(&self.files, link, path).cloned();
        links.map(|link| (link.target.clone(), leads(link))).collect()
    }

    /// What a wikilink to `to` should say in the note `from`. `None` if none can lead there.
    pub fn link_text(&self, from: &VaultPath, to: &VaultPath) -> Option<String> {
        let strip = |text: &str| match to.is_note() {
            true => text[..text.len() - 3].to_owned(),
            false => text.to_owned(),
        };
        let works = |text: &String| {
            !text.contains(['[', ']', '|', '#'])
                && self.files.resolve(LinkKind::Wiki, text, from) == Some(to)
        };
        [strip(to.name()), strip(to.as_str())].into_iter().find(works)
    }

    /// Where a link written as `target`, which may have an anchor, leads from the note `from`.
    pub fn destination(
        &self,
        kind: LinkKind,
        target: &str,
        from: &VaultPath,
    ) -> Option<Destination> {
        let (file, anchor) = match target.split_once('#') {
            Some((file, anchor)) => (file, Some(anchor)),
            None => (target, None),
        };
        let path = match file.trim() {
            "" => from,
            file => self.files.resolve(kind, file, from)?,
        };
        let line = anchor.and_then(|anchor| {
            let text = self.read(path)?;
            let start = Note::parse(&text).find_anchor(anchor)?;
            Some(text[..start].matches('\n').count())
        });
        Some(Destination { path: path.clone(), line })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use nomoji_vault::Vault;
    use proptest::prelude::*;

    use super::*;

    fn path(raw: &str) -> VaultPath {
        VaultPath::new(raw).unwrap()
    }

    fn vault(notes: &BTreeMap<String, String>) -> (tempfile::TempDir, Index) {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in notes {
            let file = dir.path().join(name);
            fs::create_dir_all(file.parent().unwrap()).unwrap();
            fs::write(file, text).unwrap();
        }
        let index = Index::build(&Vault::open(dir.path()).unwrap(), &|| true).unwrap();
        (dir, index)
    }

    #[test]
    fn the_graph_has_each_link_once() {
        let notes = [
            ("a.md", "#t [[b]] [[B|again]] [[a]] ![[i.png]] [[#x]] [[Later]] [x](sub/later.md)"),
            ("b.md", "[[a]] [[later]] [web](https://example.com)"),
            ("i.png", ""),
            ("sub/c.md", "alone"),
        ];
        let notes = notes.map(|(name, text)| (name.to_owned(), text.to_owned())).into();
        let (_dir, index) = vault(&notes);
        let graph = index.graph();
        let names: Vec<_> = graph.notes.iter().map(|(path, _)| path.as_str()).collect();
        assert_eq!(names, ["a.md", "b.md", "sub/c.md"]);
        assert_eq!(graph.notes[0].1, ["t"]);
        assert_eq!(graph.missing, ["Later"]);
        assert_eq!(graph.links, [(0, 1), (0, 3), (1, 3)]);
    }

    #[test]
    fn shows_linked_and_unlinked_mentions() {
        let notes = [
            ("Blue Moon.md", "Itself: [[Blue Moon]]"),
            ("a.md", "x\nSee [[blue moon|it]] and Blue  moon.\n"),
            ("b.md", "blue moons are not it. Once in a *blue* moon."),
            ("c.md", "[blue moon](https://example.com)"),
        ];
        let notes = notes.map(|(name, text)| (name.to_owned(), text.to_owned())).into();
        let (_dir, index) = vault(&notes);
        let found = index.backlinks(&path("Blue Moon.md")).unwrap();
        let show = |mentions: &[Mentions]| -> Vec<(String, usize, String)> {
            let lines = mentions.iter().flat_map(|note| {
                note.excerpts.iter().map(move |line| (note.path.to_string(), line))
            });
            let matched = |line: &crate::Excerpt| {
                line.parts.iter().filter(|p| p.matched).map(|p| p.text.as_str()).collect()
            };
            lines.map(|(path, line)| (path, line.line, matched(line))).collect()
        };
        assert_eq!(found.linked_notes, 1);
        assert_eq!(show(&found.linked), [("a.md".into(), 1, "[[blue moon|it]]".into())]);
        let unlinked = show(&found.unlinked);
        assert_eq!(
            unlinked,
            [
                ("a.md".into(), 1, "Blue  moon".into()),
                ("b.md".into(), 0, "blue* moon".into()),
                // Only links within the vault are links.
                ("c.md".into(), 0, "blue moon".into()),
            ]
        );
    }

    #[test]
    fn links_lead_to_lines() {
        let notes = [("a.md", ""), ("b.md", "x\r\n\r\n## Some Heading\r\n")];
        let notes = notes.map(|(name, text)| (name.to_owned(), text.to_owned())).into();
        let (_dir, index) = vault(&notes);
        let go = |target: &str| {
            let found = index.destination(LinkKind::Wiki, target, &path("a.md"))?;
            Some((found.path.to_string(), found.line))
        };
        assert_eq!(go("b#some heading"), Some(("b.md".into(), Some(2))));
        assert_eq!(go("b#none"), Some(("b.md".into(), None)));
        assert_eq!(go("#x"), Some(("a.md".into(), None)));
        assert_eq!(go("none"), None);
    }

    /// The rules for wikilinks again, written to be obvious instead of fast.
    fn reference_count(notes: &BTreeMap<String, String>, target: &str, from: &str) -> usize {
        let folder =
            from.rsplit_once('/').map_or(String::new(), |(folder, _)| format!("{folder}/"));
        let leads_to = |link: &str| -> Option<String> {
            let link = link.split(['|', '#']).next()?.to_lowercase();
            let wanted = format!("{link}.md");
            let exact = |name: &&String| name.to_lowercase() == wanted;
            let ending = |name: &&String| name.to_lowercase().ends_with(&format!("/{wanted}"));
            if let Some(found) = notes.keys().find(exact) {
                return Some(found.clone());
            }
            let mut found: Vec<_> = notes.keys().filter(ending).collect();
            found.sort_by_key(|name| (!name.starts_with(&folder), name.len(), *name));
            found.first().map(|found| found.to_string())
        };
        let mut count = 0;
        for piece in notes[from].split("[[").skip(1) {
            if let Some((link, _)) = piece.split_once("]]")
                && leads_to(link).as_deref() == Some(target)
            {
                count += 1;
            }
        }
        count
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(400))]
        #[test]
        fn backlink_counts_match_the_reference(
            files in proptest::collection::btree_set("(x/|y/|x/y/)?[abC]", 2..9),
            links in proptest::collection::vec(
                (0..9usize, "(x/|y/|x/y/)?[abcA](#h)?(\\|alias)?"), 0..40,
            ),
        ) {
            let lower: std::collections::BTreeSet<_> =
                files.iter().map(|name| name.to_lowercase()).collect();
            prop_assume!(lower.len() == files.len());
            let names: Vec<_> = files.iter().map(|name| format!("{name}.md")).collect();
            let mut notes: BTreeMap<_, _> =
                names.iter().map(|name| (name.clone(), String::new())).collect();
            for (index, link) in links {
                notes.get_mut(&names[index % names.len()]).unwrap().push_str(&format!("See [[{link}]]. "));
            }
            let (_dir, index) = vault(&notes);
            for target in &names {
                let found: BTreeMap<_, _> = index
                    .backlink_counts(&path(target))
                    .into_iter()
                    .map(|(from, count)| (from.to_string(), count))
                    .collect();
                for from in names.iter().filter(|from| *from != target) {
                    let expected = reference_count(&notes, target, from);
                    prop_assert_eq!(found.get(from).copied().unwrap_or(0), expected, "{} to {}", from, target);
                }
            }
        }
    }
}
