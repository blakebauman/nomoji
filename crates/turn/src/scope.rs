//! Which paths a turn may touch.

use std::collections::HashSet;
use std::fmt;

use nomoji_vault::VaultPath;

use crate::Refusal;

/// A pattern for paths. `*` and `?` stand for any characters and any one character within a name,
/// and `**` as a whole name stands for any number of folders, or for everything under a folder.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Glob(String);

const ANY_DEPTH: &str = "**";

impl Glob {
    pub fn new(pattern: &str) -> Result<Self, Refusal> {
        let bad = |name: &str| name.is_empty() || name == "." || name == "..";
        // Matching takes time in proportion to the length.
        if pattern.len() > 1000 || pattern.contains('\\') || pattern.split('/').any(bad) {
            return Err(Refusal::BadScope(pattern.to_owned()));
        }
        Ok(Self(pattern.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn matches(&self, path: &VaultPath) -> bool {
        let names: Vec<&str> = path.as_str().split('/').collect();
        let pattern: Vec<&str> = self.0.split('/').collect();
        meet(&pattern, &names, &|name| *name == ANY_DEPTH, &|_| false, &|pattern, name| {
            let (pattern, name): (Vec<_>, Vec<_>) =
                (pattern.chars().collect(), name.chars().collect());
            meet(&pattern, &name, &|c| *c == '*', &|_| false, &|p, n| *p == '?' || p == n)
        })
    }

    /// Whether this matches everything that `other` does. May say no when it does.
    pub fn contains(&self, other: &Self) -> bool {
        let (a, b): (Vec<&str>, Vec<&str>) =
            (self.0.split('/').collect(), other.0.split('/').collect());
        let deep = |name: &&str| *name == ANY_DEPTH;
        meet(&a, &b, &deep, &|_| false, &|a, b| {
            let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
            !deep(&b.iter().collect::<String>().as_str())
                && meet(&a, &b, &|c| *c == '*', &|_| false, &|a, b| {
                    a == b || (*a == '?' && *b != '*')
                })
        })
    }

    /// Whether some path could match both. Ignores case, as some disks do.
    pub fn overlaps(&self, other: &Self) -> bool {
        let (a, b) = (self.0.to_lowercase(), other.0.to_lowercase());
        let (a, b): (Vec<&str>, Vec<&str>) = (a.split('/').collect(), b.split('/').collect());
        let deep = |name: &&str| *name == ANY_DEPTH;
        meet(&a, &b, &deep, &deep, &|a, b| {
            let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
            let star = |c: &char| *c == '*';
            meet(&a, &b, &star, &star, &|a, b| *a == '?' || *b == '?' || a == b)
        })
    }
}

impl fmt::Display for Glob {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Whether one sequence could match both patterns. Wild items stand for any number of items.
fn meet<T>(
    a: &[T],
    b: &[T],
    wild_a: &dyn Fn(&T) -> bool,
    wild_b: &dyn Fn(&T) -> bool,
    same: &dyn Fn(&T, &T) -> bool,
) -> bool {
    let mut seen = HashSet::new();
    let mut todo = vec![(0, 0)];
    while let Some((i, j)) = todo.pop() {
        if !seen.insert((i, j)) {
            continue;
        }
        let (x, y) = (a.get(i), b.get(j));
        let (x_wild, y_wild) = (x.is_some_and(wild_a), y.is_some_and(wild_b));
        match (x, y) {
            (None, None) => return true,
            (Some(x), Some(y)) if !x_wild && !y_wild && same(x, y) => todo.push((i + 1, j + 1)),
            _ => {}
        }
        if x_wild {
            // It stands for nothing, or takes in the other's next item.
            todo.push((i + 1, j));
            if y.is_some() {
                todo.push((i, j + 1));
            }
        }
        if y_wild {
            todo.push((i, j + 1));
            if x.is_some() {
                todo.push((i + 1, j));
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn glob(pattern: &str) -> Glob {
        Glob::new(pattern).unwrap()
    }

    #[test]
    fn globs_match_paths() {
        for (pattern, path, expected) in [
            ("**", "a.md", true),
            ("a/**", "a/b/c.md", true),
            ("a/**", "ab/c.md", false),
            ("a/*.md", "a/b.md", true),
            ("a/*.md", "a/b/c.md", false),
            ("a/**/c.md", "a/c.md", true),
            ("a/**/c.md", "a/x/y/c.md", true),
            ("?.md", "é.md", true),
            ("?.md", "ab.md", false),
            ("a*c*.md", "abcbd.md", true),
            ("Notes/**", "notes/a.md", false),
            ("a.md", "a.md", true),
            ("[a].md", "a.md", false),
        ] {
            assert_eq!(
                glob(pattern).matches(&VaultPath::new(path).unwrap()),
                expected,
                "{pattern} {path}"
            );
        }
        for pattern in ["", "/a", "a/", "a//b", "../a", "a/../b", "./a", "a\\b"] {
            assert!(Glob::new(pattern).is_err(), "{pattern}");
        }
    }

    #[test]
    fn overlaps_are_found() {
        for (a, b, expected) in [
            ("a/**", "**/b.md", true),
            ("a/**", "b/**", false),
            ("a/*", "a/b/*", false),
            ("a/**", "A/b.md", true),
            ("*a.md", "b*.md", true),
            ("a*.md", "b*.md", false),
            ("a?.md", "?b.md", true),
            ("**/x/**", "**/y/**", true),
            ("a/*.md", "a/*.txt", false),
        ] {
            assert_eq!(glob(a).overlaps(&glob(b)), expected, "{a} {b}");
            assert_eq!(glob(b).overlaps(&glob(a)), expected, "{b} {a}");
        }
    }

    proptest! {
        #[test]
        fn globs_that_match_one_path_overlap(
            a in "([ab?*]{1,2}|\\*\\*)(/([ab?*]{1,2}|\\*\\*)){0,2}",
            b in "([ab?*]{1,2}|\\*\\*)(/([ab?*]{1,2}|\\*\\*)){0,2}",
            path in "[ab]{1,2}(/[ab]{1,2}){0,2}",
        ) {
            let (a, b, path) = (glob(&a), glob(&b), VaultPath::new(&path).unwrap());
            if a.matches(&path) && b.matches(&path) {
                prop_assert!(a.overlaps(&b));
            }
        }
    }

    #[test]
    fn contains_only_what_is_within() {
        let glob = |pattern: &str| Glob::new(pattern).unwrap();
        for (outer, inner) in [
            ("**", "a/*/**"),
            ("a/**", "a/b/*.md"),
            ("a/**", "a/**"),
            ("a/*", "a/?b*"),
            ("**/x.md", "a/**/x.md"),
            ("a?.md", "a?.md"),
        ] {
            assert!(glob(outer).contains(&glob(inner)), "{outer} {inner}");
        }
        for (outer, inner) in [
            ("a/**", "**"),
            ("a/**", "*/b"),
            ("a/*", "a/**"),
            ("a/?", "a/*"),
            ("a/**", "A/b"),
            ("a/*.md", "a/b/c.md"),
            ("a*", "**"),
        ] {
            assert!(!glob(outer).contains(&glob(inner)), "{outer} {inner}");
        }
    }
}
