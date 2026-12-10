//! Combining two changes to one text.

use std::ops::Range;
use std::time::Duration;

use similar::{DiffTag, TextDiff};

/// Part of the result of a merge.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Chunk {
    /// At most one side changed this.
    Merged(String),
    /// Both sides changed this, differently.
    Conflict { ours: String, base: String, theirs: String },
}

/// Applies to `base` both the change that led to `ours` and the one that led to `theirs`. Changes
/// to the same line, or to neighboring lines, are conflicts unless they are identical.
pub fn merge(base: &str, ours: &str, theirs: &str) -> Vec<Chunk> {
    let (base, ours, theirs) = (lines(base), lines(ours), lines(theirs));
    let mut our_edits = edits(&base, &ours).into_iter().peekable();
    let mut their_edits = edits(&base, &theirs).into_iter().peekable();
    let mut chunks = Vec::new();
    // How far each text has been dealt with.
    let (mut at, mut our_at, mut their_at) = (0, 0, 0);
    loop {
        let next = match (our_edits.peek(), their_edits.peek()) {
            (Some(a), Some(b)) => a.0.start.min(b.0.start),
            (Some(edit), None) | (None, Some(edit)) => edit.0.start,
            (None, None) => break,
        };
        push(&mut chunks, &base[at..next]);
        our_at += next - at;
        their_at += next - at;
        at = next;

        // Everything that touches the edit, and whatever touches that.
        let mut end = next;
        let (mut our_len, mut their_len) = (None, None);
        loop {
            if let Some((old, new)) = our_edits.next_if(|(old, _)| old.start <= end) {
                end = end.max(old.end);
                our_len = Some((old.end, new.end));
            } else if let Some((old, new)) = their_edits.next_if(|(old, _)| old.start <= end) {
                end = end.max(old.end);
                their_len = Some((old.end, new.end));
            } else {
                break;
            }
        }
        // After its last edit, a side is the same as the base.
        let side_end = |last: Option<(usize, usize)>, from: usize| match last {
            Some((old_end, new_end)) => new_end + (end - old_end),
            None => from + (end - at),
        };
        let (our_end, their_end) = (side_end(our_len, our_at), side_end(their_len, their_at));
        let (mine, yours) = (&ours[our_at..our_end], &theirs[their_at..their_end]);
        if our_len.is_none() || mine == yours {
            push(&mut chunks, yours);
        } else if their_len.is_none() {
            push(&mut chunks, mine);
        } else {
            let (ours, base, theirs) = (mine.concat(), base[at..end].concat(), yours.concat());
            chunks.push(Chunk::Conflict { ours, base, theirs });
        }
        (at, our_at, their_at) = (end, our_end, their_end);
    }
    push(&mut chunks, &base[at..]);
    chunks
}

fn push(chunks: &mut Vec<Chunk>, lines: &[&str]) {
    if lines.is_empty() {
        return;
    }
    match chunks.last_mut() {
        Some(Chunk::Merged(text)) => text.push_str(&lines.concat()),
        _ => chunks.push(Chunk::Merged(lines.concat())),
    }
}

fn lines(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

/// The ranges of lines that differ.
fn edits(old: &[&str], new: &[&str]) -> Vec<(Range<usize>, Range<usize>)> {
    let diff = TextDiff::configure().timeout(Duration::from_millis(250)).diff_slices(old, new);
    let changed = diff.ops().iter().filter(|op| op.tag() != DiffTag::Equal);
    changed.map(|op| (op.old_range(), op.new_range())).collect()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// The result, with conflicts as `<ours|base|theirs>`.
    fn merged(base: &str, ours: &str, theirs: &str) -> String {
        let chunks = merge(base, ours, theirs).into_iter();
        let shown = chunks.map(|chunk| match chunk {
            Chunk::Merged(text) => text,
            Chunk::Conflict { ours, base, theirs } => format!("<{ours}|{base}|{theirs}>"),
        });
        shown.collect()
    }

    #[test]
    fn separate_changes_combine() {
        assert_eq!(merged("a\nb\nc\n", "A\nb\nc\n", "a\nb\nC\n"), "A\nb\nC\n");
        assert_eq!(merged("a\nb\nc\n", "x\na\nb\nc\n", "a\nb\n"), "x\na\nb\n");
        assert_eq!(merged("a\nb\nc", "a\nb\nc\nd", "X\na\nb\nc"), "X\na\nb\nc\nd");
        assert_eq!(
            merged("a\r\nb\r\nc\r\n", "a\r\nb\r\nc\r\nd\r\n", "b\r\nc\r\n"),
            "b\r\nc\r\nd\r\n"
        );
        assert_eq!(merged("a\nb\n", "a\nX\n", "a\nX\n"), "a\nX\n");
    }

    #[test]
    fn changes_to_the_same_place_conflict() {
        assert_eq!(merged("a\nb\nc\n", "a\nX\nc\n", "a\nY\nc\n"), "a\n<X\n|b\n|Y\n>c\n");
        assert_eq!(merged("a\nb\n", "a\nX\nb\n", "a\nY\nb\n"), "a\n<X\n||Y\n>b\n");
        // Neighbors.
        assert_eq!(merged("a\nb\n", "X\nb\n", "a\nY\n"), "<X\nb\n|a\nb\n|a\nY\n>");
        assert_eq!(merged("a\nb\nc\n", "", "a\nY\nc\n"), "<|a\nb\nc\n|a\nY\nc\n>");
    }

    proptest! {
        #[test]
        fn merging_loses_nothing(
            base in "([abc]\n){0,6}", ours in "([abc]\n){0,6}", theirs in "([abc]\n){0,6}",
        ) {
            prop_assert_eq!(merged(&base, &ours, &base), ours.clone());
            prop_assert_eq!(merged(&base, &base, &theirs), theirs.clone());
            prop_assert_eq!(merged(&base, &ours, &ours), ours.clone());
            // Choosing one side everywhere never invents or repeats the base.
            let chunks = merge(&base, &ours, &theirs);
            let original: String = chunks.iter().map(|chunk| match chunk {
                Chunk::Merged(_) => "",
                Chunk::Conflict { base, .. } => base,
            }).collect();
            prop_assert!(original.len() <= base.len());
        }
    }
}
