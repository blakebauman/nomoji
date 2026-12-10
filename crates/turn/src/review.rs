//! What the human has made of agents' turns.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::time::Duration;

use nomoji_vault::VaultPath;
use serde::{Deserialize, Serialize};
use similar::{DiffTag, TextDiff};

use crate::{Actor, Op, Session, SessionError, TurnRecord, TurnState};

const REVIEWS: &str = "reviews.json";

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct Reviews {
    /// The turns that the human has accepted.
    #[serde(default)]
    accepted: BTreeSet<String>,
    /// What to do next, by the turn that it replies to, until the agent begins.
    #[serde(default)]
    replies: BTreeMap<String, String>,
}

/// Lines that an agent's turn wrote, which the human has not reviewed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Highlight {
    pub turn: String,
    pub actor: Actor,
    /// Counted from 0.
    pub lines: Vec<Range<usize>>,
}

impl Session {
    fn reviews(&mut self) -> Result<&mut Reviews, SessionError> {
        let reviews = match self.reviews.take() {
            Some(reviews) => reviews,
            None => match self.vault.read_state(REVIEWS)? {
                Some(json) => serde_json::from_slice(&json).map_err(SessionError::Reviews)?,
                None => Reviews::default(),
            },
        };
        Ok(self.reviews.insert(reviews))
    }

    fn save_reviews(&mut self, reviews: Reviews) -> Result<(), SessionError> {
        self.vault.write_state(REVIEWS, &serde_json::to_vec_pretty(&reviews)?)?;
        self.reviews = Some(reviews);
        self.history_version += 1;
        Ok(())
    }

    /// Agents' turns that have ended and that the human has neither accepted nor reverted, newest
    /// first.
    pub fn unreviewed_turns(&mut self) -> Result<Vec<TurnRecord>, SessionError> {
        let accepted = self.reviews()?.accepted.clone();
        let turns = self.turns()?.values().rev();
        Ok(turns.filter(|turn| needs_review(turn, &accepted)).cloned().collect())
    }

    /// Whether a turn is one of [`Self::unreviewed_turns`].
    pub fn awaits_review(&mut self, turn: &TurnRecord) -> Result<bool, SessionError> {
        Ok(needs_review(turn, &self.reviews()?.accepted))
    }

    /// Accepts an agent's turn.
    pub fn accept_turn(&mut self, id: &str) -> Result<(), SessionError> {
        self.turn(id)?;
        let mut reviews = self.reviews()?.clone();
        reviews.accepted.insert(id.to_owned());
        self.save_reviews(reviews)
    }

    /// Says what an agent should do next. It is the intent of the next turn that the agent asks
    /// for in reply. An empty reply withdraws it.
    pub fn reply_to_turn(&mut self, id: &str, reply: &str) -> Result<(), SessionError> {
        self.turn(id)?;
        let mut reviews = self.reviews()?.clone();
        if reply.trim().is_empty() {
            reviews.replies.remove(id);
        } else {
            reviews.replies.insert(id.to_owned(), reply.trim().to_owned());
        }
        self.save_reviews(reviews)
    }

    /// The replies that no agent has begun on, by the turn that each is to.
    pub fn replies(&mut self) -> Result<&BTreeMap<String, String>, SessionError> {
        Ok(&self.reviews()?.replies)
    }

    /// The lines of a file that unreviewed turns wrote, newest turn first.
    pub fn highlights(&mut self, path: &VaultPath) -> Result<Vec<Highlight>, SessionError> {
        let accepted = self.reviews()?.accepted.clone();
        let turns = self.turns_of(path)?;
        if !turns.iter().any(|turn| needs_review(turn, &accepted)) {
            return Ok(Vec::new());
        }
        let Ok(now) = String::from_utf8(self.vault.read(path)?) else { return Ok(Vec::new()) };
        let mut name = path.to_string();
        let mut found = Vec::new();
        for turn in turns {
            let Some(change) = turn.changes.iter().find(|change| change.path == name) else {
                continue;
            };
            if needs_review(&turn, &accepted)
                && let Some(left) = self.version(&change.after, &now)
                && (change.op == Op::Created || change.before.is_some())
                && let Some(before) = match change.op {
                    Op::Created => Some(String::new()),
                    _ => self.version(&change.before, &now),
                }
            {
                let lines = written(&before, &left, &now);
                if !lines.is_empty() {
                    let (turn, actor) = (turn.turn.clone(), turn.actor.clone());
                    found.push(Highlight { turn, actor, lines });
                }
            }
            if let Some(from) = &change.from {
                name.clone_from(from);
            }
        }
        Ok(found)
    }

    fn version(&self, version: &Option<crate::record::FileVersion>, now: &str) -> Option<String> {
        let sha256 = &version.as_ref()?.sha256;
        if nomoji_vault::ContentHash::of(now.as_bytes()).to_string() == *sha256 {
            return Some(now.to_owned());
        }
        String::from_utf8(self.kept(sha256)?).ok()
    }
}

fn needs_review(turn: &TurnRecord, accepted: &BTreeSet<String>) -> bool {
    matches!(turn.actor, Actor::Agent(_))
        && matches!(turn.state, TurnState::Completed | TurnState::Abandoned)
        // One that changed nothing has only a memo to read.
        && (!turn.changes.is_empty() || turn.state == TurnState::Completed)
        && !accepted.contains(&turn.turn)
}

/// The lines of `now` that a change from `before` to `left` wrote.
fn written(before: &str, left: &str, now: &str) -> Vec<Range<usize>> {
    let lines = |text: &str| -> Vec<String> {
        text.split_inclusive('\n').map(|line| line.trim_end_matches(['\r', '\n']).into()).collect()
    };
    let (before, left, now) = (lines(before), lines(left), lines(now));
    let mut wrote = vec![false; left.len()];
    for op in diff(&before, &left) {
        if op.tag() != DiffTag::Equal {
            op.new_range().for_each(|line| wrote[line] = true);
        }
    }
    let mut found: Vec<Range<usize>> = Vec::new();
    for op in diff(&left, &now).iter().filter(|op| op.tag() == DiffTag::Equal) {
        for (old, new) in op.old_range().zip(op.new_range()) {
            match found.last_mut() {
                _ if !wrote[old] => {}
                Some(last) if last.end == new => last.end += 1,
                _ => found.push(new..new + 1),
            }
        }
    }
    found
}

/// Whether going from `current` to `next` loses lines that are from `original`.
pub(crate) fn removes_lines_of(original: &str, current: &str, next: &str) -> bool {
    let lines = |text: &str| -> Vec<String> {
        text.split_inclusive('\n').map(|line| line.trim_end_matches(['\r', '\n']).into()).collect()
    };
    let (original, current, next) = (lines(original), lines(current), lines(next));
    let mut old = vec![false; current.len()];
    for op in diff(&original, &current).iter().filter(|op| op.tag() == DiffTag::Equal) {
        op.new_range().for_each(|line| old[line] = !current[line].trim().is_empty());
    }
    let changes = diff(&current, &next);
    let mut lost = changes.iter().filter(|op| op.tag() != DiffTag::Equal);
    lost.any(|op| op.old_range().any(|line| old[line]))
}

fn diff(old: &[String], new: &[String]) -> Vec<similar::DiffOp> {
    let (old, new): (Vec<&str>, Vec<&str>) =
        (old.iter().map(String::as_str).collect(), new.iter().map(String::as_str).collect());
    let diff = TextDiff::configure().timeout(Duration::from_millis(250)).diff_slices(&old, &new);
    diff.ops().to_vec()
}

#[cfg(test)]
mod tests {
    use std::fs;

    use jiff::SignedDuration;
    use nomoji_vault::ContentHash;

    use super::*;
    use crate::{AgentWrite, Budget, Edit, Glob, Grant, Memo, TurnRequest};

    #[test]
    fn written_lines_are_found_after_later_edits() {
        assert_eq!(written("a\nb\nc\n", "a\nX\nc\nY\n", "a\nX\nc\nY\n"), [1..2, 3..4]);
        assert_eq!(
            written("a\nb\n", "a\nX\nY\nb\n", "new\na\nX\nmine\nb\n"),
            std::slice::from_ref(&(2..3))
        );
        assert_eq!(written("", "a\r\nb\r\n", "a\r\nb\r\n"), std::slice::from_ref(&(0..2)));
        assert_eq!(written("a\nb\n", "a\n", "a\n"), []);
    }

    #[test]
    fn a_turn_is_highlighted_until_it_is_reviewed() {
        let dir = tempfile::tempdir().unwrap();
        let mut session =
            Session::open_with_trash(dir.path(), |path| fs::remove_file(path)).unwrap();
        let (a, b) = (VaultPath::new("a.md").unwrap(), VaultPath::new("b.md").unwrap());
        session.create_note(&a, "1\n2\n").unwrap();
        let request = TurnRequest {
            gates: crate::Gates::NONE,
            actor: Actor::Agent("x".into()),
            read: Vec::new(),
            write: vec![Glob::new("**").unwrap()],
            intent: "Add a line".into(),
            budget: Budget {
                files: 9,
                bytes: 99,
                time: SignedDuration::from_hours(1),
                tokens: None,
            },
            replies_to: None,
        };
        let Grant::Granted(turn) = session.request_turn(request.clone(), false).unwrap() else {
            panic!()
        };
        let edit = Edit {
            path: a.clone(),
            expected: ContentHash::of(b"1\n2\n"),
            content: "1\nnew\n2\n".into(),
        };
        assert_eq!(
            session.write_as(&turn, &AgentWrite::Edit(edit)).unwrap(),
            crate::Wrote::Done(Vec::new())
        );
        assert_eq!(session.unreviewed_turns().unwrap().len(), 0);
        let memo = Memo { body: "Done".into(), ..Memo::default() };
        session.complete_turn(&turn, &memo).unwrap();
        session.move_entry(&a, &b, &[]).unwrap();
        let note = session.open_note(&b).unwrap();
        session.save_note(&b, "0\n1\nnew\n2\n", note.hash).unwrap();
        session.close_note(&b).unwrap();

        assert_eq!(session.unreviewed_turns().unwrap().len(), 1);
        let found = session.highlights(&b).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!((&found[0].turn, &found[0].lines[..]), (&turn, std::slice::from_ref(&(2..3))));

        session.reply_to_turn(&turn, " Now another ").unwrap();
        assert_eq!(session.replies().unwrap()[&turn], "Now another");
        session.accept_turn(&turn).unwrap();
        drop(session);
        let mut session = Session::open(dir.path()).unwrap();
        assert_eq!(session.unreviewed_turns().unwrap().len(), 0);
        assert_eq!(session.highlights(&b).unwrap(), []);
        // The reply is the next turn's intent.
        let request = TurnRequest { replies_to: Some(turn.clone()), ..request };
        let Grant::Granted(next) = session.request_turn(request, false).unwrap() else { panic!() };
        let record = session.turn(&next).unwrap();
        assert_eq!(
            (record.intent.as_deref(), record.replies_to),
            (Some("Now another"), Some(turn))
        );
        assert!(session.replies().unwrap().is_empty());
        assert!(session.accept_turn("nonsense").is_err());
    }
}
