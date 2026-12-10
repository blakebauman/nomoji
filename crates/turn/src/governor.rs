//! Agents' turns: who may write what, and when.
//!
//! Agents never hold leases. Their scopes keep them from each other, and leases keep them from
//! whatever the human has open.

use std::collections::BTreeSet;

use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, ZonedDateTime};
use nomoji_vault::{ContentHash, VaultError, VaultPath};
use thiserror::Error;

use crate::memo::Memo;
use crate::record::{FileVersion, format_time};
use crate::{Actor, Change, Edit, Glob, Op, Session, SessionError, TurnRecord, TurnState};

/// Why the governor refused something.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Refusal {
    #[error("not a valid scope: {0:?}")]
    BadScope(String),
    #[error("only agents ask for turns")]
    NotAgent,
    #[error("{actor} is working on an overlapping scope: {scope}")]
    ScopeBusy { actor: Actor, scope: Glob },
    #[error("the turn {0} is not active")]
    NotActive(String),
    #[error("{0} is outside this turn's scope")]
    OutOfScope(VaultPath),
    #[error("this would go over the turn's limit of {0}")]
    OverBudget(Limit),
    #[error("{0} was changed by someone else during this turn: finish it and ask for another")]
    ChangedByOther(VaultPath),
    #[error(
        "this turn moved or deleted a file that was called {0}, so it cannot use the name again"
    )]
    NameUsed(VaultPath),
    #[error("a turn needs a memo that says what was done")]
    MemoRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum Limit {
    #[error("{0} files")]
    Files(usize),
    #[error("{0} bytes")]
    Bytes(u64),
}

/// The most that a turn may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub files: usize,
    /// Counts all that is written, even if it is later replaced.
    pub bytes: u64,
    pub time: SignedDuration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnRequest {
    pub actor: Actor,
    /// What it may read, besides what it may write.
    pub read: Vec<Glob>,
    pub write: Vec<Glob>,
    pub intent: String,
    pub budget: Budget,
    /// The turn that the user replied to with this intent.
    pub replies_to: Option<String>,
}

/// What became of a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Grant {
    /// The turn's id.
    Granted(String),
    /// Pass this to [`Session::poll_turn`].
    Waiting(u64),
}

/// One thing an agent does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentWrite {
    Create { path: VaultPath, content: String },
    Edit(Edit),
    Move { from: VaultPath, to: VaultPath },
    Delete { path: VaultPath },
}

#[derive(Default)]
pub(crate) struct Governor {
    active: Vec<AgentTurn>,
    /// Oldest first.
    waiting: Vec<(u64, TurnRequest)>,
    /// Requests that were granted after waiting, until whoever asked hears of it.
    granted: Vec<(u64, String)>,
    last_ticket: u64,
}

struct AgentTurn {
    request: TurnRequest,
    record: TurnRecord,
    deadline: ZonedDateTime,
    bytes: u64,
}

/// The ids of the agents' turns that have not ended.
const ACTIVE: &str = "agent-turns.json";

/// The scopes' first overlap.
fn overlap<'a>(held: &'a TurnRequest, wanted: &TurnRequest) -> Option<&'a Glob> {
    held.write.iter().find(|held| wanted.write.iter().any(|wanted| held.overlaps(wanted)))
}

impl Session {
    /// Asks for a turn. If another holds or is waiting for an overlapping scope, this waits in
    /// line if `wait`, or is refused.
    pub fn request_turn(
        &mut self,
        request: TurnRequest,
        wait: bool,
    ) -> Result<Grant, SessionError> {
        if !matches!(request.actor, Actor::Agent(_)) {
            return Err(Refusal::NotAgent.into());
        }
        self.tick()?;
        let active = self.governor.active.iter().map(|turn| &turn.request);
        let waiting = self.governor.waiting.iter().map(|(_, request)| request);
        let busy = active.chain(waiting).find_map(|held| Some((held, overlap(held, &request)?)));
        match busy {
            None => Ok(Grant::Granted(self.grant(request)?)),
            Some(_) if wait => {
                self.governor.last_ticket += 1;
                let ticket = self.governor.last_ticket;
                self.governor.waiting.push((ticket, request));
                Ok(Grant::Waiting(ticket))
            }
            Some((held, scope)) => {
                let (actor, scope) = (held.actor.clone(), scope.clone());
                Err(Refusal::ScopeBusy { actor, scope }.into())
            }
        }
    }

    /// Whether a request that was waiting has been granted. `None` if it was not waiting, or this
    /// has already said so.
    pub fn poll_turn(&mut self, ticket: u64) -> Result<Option<Grant>, SessionError> {
        self.tick()?;
        let granted = &mut self.governor.granted;
        if let Some(index) = granted.iter().position(|(other, _)| *other == ticket) {
            return Ok(Some(Grant::Granted(granted.remove(index).1)));
        }
        let waiting = self.governor.waiting.iter().any(|(other, _)| *other == ticket);
        Ok(waiting.then_some(Grant::Waiting(ticket)))
    }

    /// Withdraws a request that is waiting.
    pub fn cancel_request(&mut self, ticket: u64) -> Result<(), SessionError> {
        self.governor.waiting.retain(|(other, _)| *other != ticket);
        self.tick()
    }

    /// The agents' turns that have not ended.
    pub fn active_turns(&self) -> impl Iterator<Item = &TurnRecord> {
        self.governor.active.iter().map(|turn| &turn.record)
    }

    /// Ends the turns that are out of time, and grants those that can now begin. Call regularly.
    pub fn tick(&mut self) -> Result<(), SessionError> {
        let now = (self.clock)();
        let late = |turn: &&AgentTurn| now.timestamp() >= turn.deadline.timestamp();
        let late: Vec<_> =
            self.governor.active.iter().filter(late).map(|turn| turn.record.turn.clone()).collect();
        for turn in late {
            self.end_agent_turn(&turn, TurnState::Abandoned, Some("It ran out of time."))?;
        }
        let mut index = 0;
        while let Some((ticket, request)) = self.governor.waiting.get(index) {
            let ahead = self.governor.waiting[..index].iter().map(|(_, request)| request);
            let active = self.governor.active.iter().map(|turn| &turn.request);
            if active.chain(ahead).any(|held| overlap(held, request).is_some()) {
                index += 1;
                continue;
            }
            let (ticket, request) = (*ticket, request.clone());
            let turn = self.grant(request)?;
            self.governor.waiting.remove(index);
            self.governor.granted.push((ticket, turn));
        }
        Ok(())
    }

    fn grant(&mut self, mut request: TurnRequest) -> Result<String, SessionError> {
        let now = (self.clock)();
        if let Some(turn) = request.replies_to.clone()
            && let Some(reply) = self.replies()?.get(&turn).cloned()
        {
            request.intent = reply;
            self.reply_to_turn(&turn, "")?;
        }
        let mut record = self.start_turn(request.actor.clone());
        record.state = TurnState::Requested.transition(TurnState::Granted)?;
        record.scope = request.write.iter().map(ToString::to_string).collect();
        record.intent = Some(request.intent.clone());
        record.replies_to = request.replies_to.clone();
        // Nothing happens in between, so there is no reason to write it down.
        record.state = record.state.transition(TurnState::Active)?;
        // This much time is as good as forever.
        let deadline = now
            .checked_add(request.budget.time)
            .unwrap_or_else(|_| Timestamp::MAX.to_zoned_datetime(TimeZone::UTC));
        let id = record.turn.clone();
        self.store(&record)?;
        self.governor.active.push(AgentTurn { request, record, deadline, bytes: 0 });
        self.save_active()?;
        Ok(id)
    }

    fn save_active(&self) -> Result<(), SessionError> {
        let ids: Vec<_> = self.active_turns().map(|record| &record.turn).collect();
        if ids.is_empty() {
            return Ok(self.vault.remove_state(ACTIVE)?);
        }
        Ok(self.vault.write_state(ACTIVE, &serde_json::to_vec(&ids)?)?)
    }

    fn agent_turn(&self, id: &str) -> Result<usize, SessionError> {
        let found = self.governor.active.iter().position(|turn| turn.record.turn == id);
        found.ok_or_else(|| Refusal::NotActive(id.to_owned()).into())
    }

    /// Fails unless the turn may read `path`.
    pub fn check_readable(&mut self, turn: &str, path: &VaultPath) -> Result<(), SessionError> {
        self.tick()?;
        let TurnRequest { read, write, .. } = &self.governor.active[self.agent_turn(turn)?].request;
        match read.iter().chain(write).any(|glob| glob.matches(path)) {
            true => Ok(()),
            false => Err(Refusal::OutOfScope(path.clone()).into()),
        }
    }

    /// Makes a change as part of an agent's turn.
    pub fn write_as(&mut self, turn: &str, write: &AgentWrite) -> Result<(), SessionError> {
        self.tick()?;
        self.record_outside()?;
        let index = self.agent_turn(turn)?;
        let paths = match write {
            AgentWrite::Create { path, .. } | AgentWrite::Delete { path } => vec![path],
            AgentWrite::Edit(Edit { path, .. }) => vec![path],
            AgentWrite::Move { from, to } => vec![from, to],
        };
        for path in &paths {
            self.check_agent_write(index, path)?;
        }
        let AgentTurn { request, record, bytes, .. } = &self.governor.active[index];
        let Budget { files, bytes: most, .. } = request.budget;
        let before = record.clone();

        // The change itself, and what the turn as a whole has then changed.
        let mut after = before.clone();
        let mut size = 0;
        let step = match write {
            AgentWrite::Create { path, content } => {
                self.check_unused(&before, path)?;
                size = content.len() as u64;
                let step = Change::created(path, content.as_bytes());
                after.changes.push(step.clone());
                step
            }
            AgentWrite::Edit(Edit { path, expected, content }) => {
                let current = self.vault.read(path)?;
                if ContentHash::of(&current) != *expected {
                    return Err(VaultError::Stale(path.clone()).into());
                }
                self.keep(&current)?;
                size = content.len() as u64;
                let step = Change::modified(path, &current, content.as_bytes());
                self.fold_edit(&mut after, path, &step, content.as_bytes());
                step
            }
            AgentWrite::Move { from, to } => {
                // Moving a file back to where it was is fine.
                let back = before.changes.iter().any(|change| {
                    change.path == from.as_str() && change.from.as_deref() == Some(to.as_str())
                });
                if !back {
                    self.check_unused(&before, to)?;
                }
                let step = Change::renamed(from, to, FileVersion::of(&self.vault.read(from)?));
                fold_move(&mut after, from, to, &step);
                step
            }
            AgentWrite::Delete { path } => {
                let current = self.vault.read(path)?;
                self.keep(&current)?;
                let step = Change::deleted(path, (FileVersion::of(&current), Some(&current)));
                self.fold_delete(&mut after, path, &step);
                step
            }
        };
        let bytes = bytes.saturating_add(size);
        if bytes > most {
            return Err(Refusal::OverBudget(Limit::Bytes(most)).into());
        }
        if after.changes.len() > files {
            return Err(Refusal::OverBudget(Limit::Files(files)).into());
        }

        self.before_write();
        self.begin_step(&after, &before, &step)?;
        self.before_write();
        if let Err(error) = self.make_agent_write(write) {
            // As in `save_note`.
            let _ = self.store(&before).and_then(|()| self.end_step());
            return Err(error);
        }
        self.before_write();
        let turn = &mut self.governor.active[index];
        (turn.record, turn.bytes) = (after, bytes);
        self.changed.extend(paths.into_iter().cloned());
        self.end_step()
    }

    fn check_agent_write(&mut self, index: usize, path: &VaultPath) -> Result<(), SessionError> {
        if let Some(holder) = self.lease_holder(path) {
            return Err(SessionError::LeaseHeld { path: path.clone(), holder: holder.clone() });
        }
        let AgentTurn { request, record, .. } = &self.governor.active[index];
        if !request.write.iter().any(|glob| glob.matches(path)) {
            return Err(Refusal::OutOfScope(path.clone()).into());
        }
        // Turns are in order of when they began. If turns on one file overlapped, neither could
        // be reverted alone.
        let id = record.turn.clone();
        let key = path.as_str().to_lowercase();
        let touches = |change: &Change| {
            change.path.to_lowercase() == key
                || change.from.as_ref().is_some_and(|from| from.to_lowercase() == key)
        };
        let later = std::ops::Bound::Excluded(id);
        let mut turns = self.turns()?.range((later, std::ops::Bound::Unbounded));
        if turns.any(|(_, record)| record.changes.iter().any(touches)) {
            return Err(Refusal::ChangedByOther(path.clone()).into());
        }
        Ok(())
    }

    /// Fails if `record` has a file that used to be called `path`: one record could not then say
    /// what happened to each.
    fn check_unused(&self, record: &TurnRecord, path: &VaultPath) -> Result<(), SessionError> {
        let key = path.as_str().to_lowercase();
        let used = record.changes.iter().any(|change| {
            let old =
                if change.op == Op::Deleted { Some(&change.path) } else { change.from.as_ref() };
            old.is_some_and(|old| old.to_lowercase() == key)
        });
        if used { Err(Refusal::NameUsed(path.clone()).into()) } else { Ok(()) }
    }

    fn fold_edit(&self, record: &mut TurnRecord, path: &VaultPath, step: &Change, after: &[u8]) {
        let Some(index) = position(record, path) else {
            record.changes.push(step.clone());
            return;
        };
        let change = &mut record.changes[index];
        let Some(before) = change.before.clone() else {
            *change = Change::created(path, after);
            return;
        };
        let original = self.kept(&before.sha256);
        let whole = Change::modified_from(path, (before, original.as_deref()), after);
        *change = Change { op: change.op, from: change.from.clone(), ..whole };
        remove_if_undone(record, index);
    }

    fn fold_delete(&self, record: &mut TurnRecord, path: &VaultPath, step: &Change) {
        let Some(index) = position(record, path) else {
            record.changes.push(step.clone());
            return;
        };
        let change = &mut record.changes[index];
        match change.before.clone() {
            None => drop(record.changes.remove(index)),
            Some(before) => {
                let original = self.kept(&before.sha256);
                let was = change.from.take().and_then(|from| VaultPath::new(&from).ok());
                let was = was.as_ref().unwrap_or(path);
                *change = Change::deleted(was, (before, original.as_deref()));
            }
        }
    }

    fn make_agent_write(&mut self, write: &AgentWrite) -> Result<(), SessionError> {
        match write {
            AgentWrite::Create { path, content } => {
                self.vault.create(path, content.as_bytes())?;
                self.base.put(&self.vault, path, content.as_bytes());
            }
            AgentWrite::Edit(Edit { path, expected, content }) => {
                self.vault.replace(path, content.as_bytes(), *expected)?;
                self.base.put(&self.vault, path, content.as_bytes());
            }
            AgentWrite::Move { from, to } => {
                self.vault.rename(from, to)?;
                self.base.rename(from, to);
            }
            AgentWrite::Delete { path } => {
                self.vault.trash(path, self.trash)?;
                self.base.remove(&self.vault, path);
            }
        }
        Ok(())
    }

    /// Ends an agent's turn, with the memo that it needs.
    pub fn complete_turn(&mut self, id: &str, memo: &Memo) -> Result<(), SessionError> {
        self.tick()?;
        let record = &self.governor.active[self.agent_turn(id)?].record;
        if memo.body.trim().is_empty() {
            return Err(Refusal::MemoRequired.into());
        }
        let mut record = record.clone();
        record.state = record.state.transition(TurnState::Completed)?;
        record.completed = Some(format_time(&(self.clock)()));
        // If this is as far as it gets, the next open completes the turn.
        self.vault.write_state(&record.memo_name(), memo.to_markdown(&record)?.as_bytes())?;
        self.end_agent_turn(id, TurnState::Completed, None)
    }

    /// Ends an agent's turn early. What it did stays done, and can be reverted.
    pub fn abandon_turn(&mut self, id: &str, reason: &str) -> Result<(), SessionError> {
        self.end_agent_turn(id, TurnState::Abandoned, Some(reason))?;
        self.tick()
    }

    fn end_agent_turn(
        &mut self,
        id: &str,
        state: TurnState,
        reason: Option<&str>,
    ) -> Result<(), SessionError> {
        let index = self.agent_turn(id)?;
        let mut record = self.governor.active[index].record.clone();
        record.state = record.state.transition(state)?;
        record.completed = Some(format_time(&(self.clock)()));
        record.reason = reason.map(str::to_owned);
        self.store(&record)?;
        self.governor.active.remove(index);
        self.save_active()
    }

    /// Ends the turns that were active when NOMOJI last stopped.
    pub(crate) fn end_left_over_turns(&mut self) -> Result<(), SessionError> {
        let Some(json) = self.vault.read_state(ACTIVE)? else { return Ok(()) };
        // If it is damaged, those turns stay active in the history, which does no harm.
        let ids: BTreeSet<String> = serde_json::from_slice(&json).unwrap_or_default();
        for id in ids {
            let Ok(mut record) = self.turn(&id) else { continue };
            if record.state != TurnState::Active {
                continue;
            }
            let state = match self.vault.read_state(&record.memo_name())? {
                Some(_) => TurnState::Completed,
                None => TurnState::Abandoned,
            };
            if state == TurnState::Abandoned {
                record.reason = Some("NOMOJI closed before it finished.".to_owned());
            }
            record.state = record.state.transition(state)?;
            record.completed = Some(format_time(&(self.clock)()));
            self.store(&record)?;
        }
        Ok(self.vault.remove_state(ACTIVE)?)
    }

    /// A turn's memo, if it has one.
    pub fn memo(&self, id: &str) -> Result<Option<String>, SessionError> {
        let memo = self.vault.read_state(&self.turn(id)?.memo_name())?;
        Ok(memo.map(|memo| String::from_utf8_lossy(&memo).into_owned()))
    }
}

fn position(record: &TurnRecord, path: &VaultPath) -> Option<usize> {
    record.changes.iter().position(|c| c.path == path.as_str() && c.op != Op::Deleted)
}

fn fold_move(record: &mut TurnRecord, from: &VaultPath, to: &VaultPath, step: &Change) {
    let Some(index) = position(record, from) else {
        record.changes.push(step.clone());
        return;
    };
    let change = &mut record.changes[index];
    change.path = to.to_string();
    if change.op != Op::Created {
        let was = change.from.take().unwrap_or_else(|| from.to_string());
        if was == to.as_str() {
            change.op = Op::Modified;
        } else {
            change.op = Op::Renamed;
            change.from = Some(was);
        }
    }
    remove_if_undone(record, index);
}

fn remove_if_undone(record: &mut TurnRecord, index: usize) {
    let change = &record.changes[index];
    if change.op == Op::Modified && change.before == change.after {
        record.changes.remove(index);
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use proptest::prelude::*;

    use super::*;

    struct Fixture {
        dir: tempfile::TempDir,
        session: Session,
    }

    const BUDGET: Budget = Budget { files: 10, bytes: 1000, time: SignedDuration::from_hours(1) };

    fn remove(path: &Path) -> std::io::Result<()> {
        fs::remove_file(path)
    }

    fn path(raw: &str) -> VaultPath {
        VaultPath::new(raw).unwrap()
    }

    fn request(agent: &str, scope: &str) -> TurnRequest {
        TurnRequest {
            actor: Actor::Agent(agent.into()),
            read: Vec::new(),
            write: vec![Glob::new(scope).unwrap()],
            intent: "Tidy up".into(),
            budget: BUDGET,
            replies_to: None,
        }
    }

    fn create(name: &str, text: &str) -> AgentWrite {
        AgentWrite::Create { path: path(name), content: text.into() }
    }

    fn edit(name: &str, before: &str, after: &str) -> AgentWrite {
        let expected = ContentHash::of(before.as_bytes());
        AgentWrite::Edit(Edit { path: path(name), expected, content: after.into() })
    }

    fn rename(from: &str, to: &str) -> AgentWrite {
        AgentWrite::Move { from: path(from), to: path(to) }
    }

    fn delete(name: &str) -> AgentWrite {
        AgentWrite::Delete { path: path(name) }
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::tempdir().unwrap();
            let session = Session::open_with_trash(dir.path(), remove).unwrap();
            Self { dir, session }
        }

        fn start(&mut self, request: TurnRequest) -> String {
            match self.session.request_turn(request, false).unwrap() {
                Grant::Granted(turn) => turn,
                Grant::Waiting(_) => panic!("waiting"),
            }
        }

        fn refusal(&mut self, turn: &str, write: &AgentWrite) -> Refusal {
            match self.session.write_as(turn, write) {
                Err(SessionError::Refused(refusal)) => refusal,
                other => panic!("{other:?}"),
            }
        }

        fn write(&mut self, turn: &str, write: &AgentWrite) {
            self.session.write_as(turn, write).unwrap();
        }

        fn changes(&self, turn: &str) -> Vec<(Op, String)> {
            let changes = self.session.turn(turn).unwrap().changes.into_iter();
            changes.map(|change| (change.op, change.path)).collect()
        }

        fn reopen(self) -> Self {
            let Self { dir, session } = self;
            drop(session);
            let session = Session::open_with_trash(dir.path(), remove).unwrap();
            Self { dir, session }
        }
    }

    #[test]
    fn a_turn_is_granted_written_to_and_completed_with_a_memo() {
        let mut f = Fixture::new();
        let turn = f.start(request("a", "notes/**"));
        f.write(&turn, &create("notes/x.md", "one"));
        f.write(&turn, &edit("notes/x.md", "one", "two"));
        let mut memo = Memo::default();
        let error = f.session.complete_turn(&turn, &memo).unwrap_err();
        assert!(matches!(error, SessionError::Refused(Refusal::MemoRequired)));
        memo.body = "## What I did\n\nWrote it.".into();
        memo.open_questions = vec!["Is \"it\"\nright? --- x: y".into()];
        f.session.complete_turn(&turn, &memo).unwrap();

        let record = f.session.turn(&turn).unwrap();
        assert_eq!(record.state, TurnState::Completed);
        assert_eq!(record.scope, ["notes/**"]);
        assert_eq!(f.changes(&turn), [(Op::Created, "notes/x.md".into())]);
        let memo = f.session.memo(&turn).unwrap().unwrap();
        let expected = format!(
            "---\nturn: \"{turn}\"\nactor: \"agent:a\"\nscope: [\"notes/**\"]\nstarted: \"{}\"\n\
             completed: \"{}\"\nstatus: \"completed\"\n\
             changes: [{{\"op\":\"created\",\"path\":\"notes/x.md\"}}]\nlinks_added: []\n\
             open_questions: [\"Is \\\"it\\\"\\nright? --- x: y\"]\nnext: null\n---\n\n\
             ## What I did\n\nWrote it.\n",
            record.started,
            record.completed.unwrap(),
        );
        assert_eq!(memo, expected);
        let refusal = f.refusal(&turn, &create("notes/y.md", ""));
        assert_eq!(refusal, Refusal::NotActive(turn));
    }

    #[test]
    fn overlapping_requests_wait_in_order_or_are_refused() {
        let mut f = Fixture::new();
        let first = f.start(request("a", "x/**"));
        f.start(request("b", "y/**"));
        let error = f.session.request_turn(request("c", "**/n.md"), false).unwrap_err();
        assert_eq!(error.to_string(), "agent:a is working on an overlapping scope: x/**");
        let wait = |f: &mut Fixture, scope: &str| match f
            .session
            .request_turn(request("c", scope), true)
        {
            Ok(Grant::Waiting(ticket)) => ticket,
            other => panic!("{other:?}"),
        };
        let (second, third) = (wait(&mut f, "x/a.md"), wait(&mut f, "x/*"));
        f.session.abandon_turn(&first, "Changed my mind.").unwrap();
        let Some(Grant::Granted(turn)) = f.session.poll_turn(second).unwrap() else { panic!() };
        assert_eq!(f.session.poll_turn(second).unwrap(), None);
        assert_eq!(f.session.poll_turn(third).unwrap(), Some(Grant::Waiting(third)));
        // These overlap no turn that is active, but must not jump the queue.
        assert!(f.session.request_turn(request("d", "x/b.md"), false).is_err());
        let fourth = wait(&mut f, "x/b.md");
        assert_eq!(f.session.poll_turn(fourth).unwrap(), Some(Grant::Waiting(fourth)));
        f.session.cancel_request(fourth).unwrap();
        f.session.cancel_request(third).unwrap();
        f.session.abandon_turn(&turn, "").unwrap();
        assert_eq!(f.session.poll_turn(third).unwrap(), None);
        let human = TurnRequest { actor: Actor::Human("x".into()), ..request("", "z") };
        assert!(f.session.request_turn(human, false).is_err());
    }

    #[test]
    fn writes_must_be_in_scope_and_not_where_the_human_is() {
        let mut f = Fixture::new();
        f.session.create_note(&path("a/mine.md"), "mine").unwrap();
        f.session.create_note(&path("b.md"), "b").unwrap();
        f.session.open_note(&path("a/mine.md")).unwrap();
        let turn =
            f.start(TurnRequest { read: vec![Glob::new("b.md").unwrap()], ..request("a", "a/**") });
        for write in
            [edit("b.md", "b", "x"), rename("b.md", "a/b.md"), create("c.md", ""), delete("b.md")]
        {
            assert!(matches!(f.refusal(&turn, &write), Refusal::OutOfScope(_)), "{write:?}");
        }
        for write in
            [edit("a/mine.md", "mine", "x"), rename("a/mine.md", "a/x.md"), delete("a/mine.md")]
        {
            let error = f.session.write_as(&turn, &write).unwrap_err();
            assert!(matches!(error, SessionError::LeaseHeld { .. }), "{write:?}");
        }
        assert!(f.session.check_readable(&turn, &path("b.md")).is_ok());
        assert!(f.session.check_readable(&turn, &path("a/mine.md")).is_ok());
        assert!(f.session.check_readable(&turn, &path("c.md")).is_err());
        // Once it is closed.
        f.session.close_note(&path("a/mine.md")).unwrap();
        f.write(&turn, &edit("a/mine.md", "mine", "x"));
    }

    #[test]
    fn the_human_can_open_whatever_an_agent_is_working_on() {
        let mut f = Fixture::new();
        f.session.create_note(&path("a.md"), "1").unwrap();
        let turn = f.start(request("a", "**"));
        f.write(&turn, &edit("a.md", "1", "2"));
        let note = f.session.open_note(&path("a.md")).unwrap();
        f.session.save_note(&path("a.md"), "3", note.hash).unwrap();
        f.session.close_note(&path("a.md")).unwrap();
        // Else neither turn could be reverted alone.
        let refusal = f.refusal(&turn, &edit("a.md", "3", "4"));
        assert_eq!(refusal, Refusal::ChangedByOther(path("a.md")));
        fs::write(f.dir.path().join("b.md"), "outside").unwrap();
        let refusal = f.refusal(&turn, &delete("b.md"));
        assert_eq!(refusal, Refusal::ChangedByOther(path("b.md")));
        f.session.abandon_turn(&turn, "").unwrap();
        let turn = f.start(request("a", "**"));
        f.write(&turn, &edit("a.md", "3", "4"));
    }

    #[test]
    fn budgets_are_enforced_and_nothing_is_written() {
        let mut f = Fixture::new();
        let budget = Budget { files: 2, bytes: 10, time: SignedDuration::from_hours(1) };
        let turn = f.start(TurnRequest { budget, ..request("a", "?.md") });
        f.write(&turn, &create("a.md", "12345"));
        f.write(&turn, &create("b.md", "1"));
        let limit = f.refusal(&turn, &create("c.md", ""));
        assert_eq!(limit, Refusal::OverBudget(Limit::Files(2)));
        let limit = f.refusal(&turn, &edit("a.md", "12345", "67890"));
        assert_eq!(limit, Refusal::OverBudget(Limit::Bytes(10)));
        assert_eq!(fs::read_to_string(f.dir.path().join("a.md")).unwrap(), "12345");
        assert!(!f.dir.path().join("c.md").exists());

        let budget = Budget { time: SignedDuration::ZERO, ..BUDGET };
        let late = f.start(TurnRequest { budget, ..request("b", "x/**") });
        assert_eq!(f.refusal(&late, &create("x/a.md", "")), Refusal::NotActive(late.clone()));
        let record = f.session.turn(&late).unwrap();
        assert_eq!(record.state, TurnState::Abandoned);
        assert_eq!(record.reason.as_deref(), Some("It ran out of time."));
        let budget = Budget { time: SignedDuration::MAX, ..BUDGET };
        f.start(TurnRequest { budget, ..request("b", "x/**") });
    }

    #[test]
    fn a_turns_changes_add_up() {
        let mut f = Fixture::new();
        for name in ["a.md", "b.md", "c.md", "d.md"] {
            f.session.create_note(&path(name), name).unwrap();
        }
        let turn = f.start(request("a", "**"));
        f.write(&turn, &create("new.md", "1"));
        f.write(&turn, &rename("new.md", "newer.md"));
        f.write(&turn, &edit("newer.md", "1", "2"));
        f.write(&turn, &create("brief.md", "1"));
        f.write(&turn, &delete("brief.md"));
        f.write(&turn, &rename("a.md", "x.md"));
        f.write(&turn, &edit("x.md", "a.md", "2"));
        f.write(&turn, &rename("x.md", "y.md"));
        f.write(&turn, &rename("b.md", "x/b.md"));
        f.write(&turn, &delete("x/b.md"));
        f.write(&turn, &edit("c.md", "c.md", "2"));
        f.write(&turn, &edit("c.md", "2", "c.md"));
        f.write(&turn, &rename("d.md", "e.md"));
        f.write(&turn, &rename("e.md", "d.md"));
        assert_eq!(
            f.changes(&turn),
            [
                (Op::Created, "newer.md".into()),
                (Op::Renamed, "y.md".into()),
                (Op::Deleted, "b.md".into()),
            ]
        );
        let renamed = f.session.turn(&turn).unwrap().changes[1].clone();
        assert_eq!(renamed.from.as_deref(), Some("a.md"));
        assert_ne!(renamed.before, renamed.after);
        for write in [create("b.md", ""), rename("c.md", "a.md"), create("A.md", "")] {
            assert!(matches!(f.refusal(&turn, &write), Refusal::NameUsed(_)), "{write:?}");
        }
    }

    #[test]
    fn a_turn_that_is_cut_short_is_abandoned_with_what_it_did() {
        let steps = [
            create("new.md", "1"),
            edit("a.md", "a", "b"),
            rename("a.md", "x.md"),
            rename("x.md", "y.md"),
            edit("y.md", "b", "c"),
            delete("new.md"),
            delete("y.md"),
        ];
        for (index, step) in steps.iter().enumerate() {
            for writes in 0..3 {
                let mut f = Fixture::new();
                f.session.create_note(&path("a.md"), "a").unwrap();
                // Has the content that a.md will have.
                f.session.create_note(&path("same.md"), "b").unwrap();
                let turn = f.start(request("a", "**"));
                for step in &steps[..index] {
                    f.write(&turn, step);
                }
                let before = f.changes(&turn);
                f.session.writes_before_crash = Some(writes);
                let session = std::panic::AssertUnwindSafe(&mut f.session);
                let write = move || { session }.0.write_as(&turn, step);
                assert!(std::panic::catch_unwind(write).is_err());
                let mut f = f.reopen();
                let human = f.session.human.clone();
                let turns = f.session.turns().unwrap().values().cloned();
                let agents = turns.filter(|r| r.actor != human).collect::<Vec<_>>();
                let [record] = &agents[..] else { panic!("{agents:#?}") };
                assert_eq!(record.state, TurnState::Abandoned);
                let changes = f.changes(&record.turn);
                assert_eq!(changes != before, writes == 2 && changed_by(step), "{step:?} {writes}");
                // What it says is what is on disk.
                for (op, name) in changes {
                    let there = f.dir.path().join(&name).exists();
                    assert_eq!(there, op != Op::Deleted, "{step:?} {writes} {name}");
                }
            }
        }
        /// Whether a step changes which files the turn changed and how.
        fn changed_by(step: &AgentWrite) -> bool {
            !matches!(step, AgentWrite::Edit(Edit { path, .. }) if path.as_str() == "y.md")
        }
    }

    #[test]
    fn a_memo_that_was_written_in_time_completes_the_turn() {
        let mut f = Fixture::new();
        let turn = f.start(request("a", "**"));
        let record = f.session.turn(&turn).unwrap();
        f.session.vault.write_state(&record.memo_name(), b"memo").unwrap();
        let f = f.reopen();
        assert_eq!(f.session.turn(&turn).unwrap().state, TurnState::Completed);
    }

    #[derive(Debug, Clone)]
    enum Step {
        Request(usize, String, bool),
        End(prop::sample::Index),
        Write(prop::sample::Index, String),
    }

    fn step() -> impl Strategy<Value = Step> {
        let scope = || "([abA*]|\\*\\*)(/([ab?*]|\\*\\*)){0,2}";
        prop_oneof![
            3 => (0..3usize, scope(), any::<bool>()).prop_map(|(a, s, w)| Step::Request(a, s, w)),
            1 => any::<prop::sample::Index>().prop_map(Step::End),
            3 => (any::<prop::sample::Index>(), "[ab](/[ab]){0,2}\\.md").prop_map(|(i, p)| Step::Write(i, p)),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(32))]

        #[test]
        fn two_agents_never_both_have_write_access(steps in prop::collection::vec(step(), 1..24)) {
            let mut f = Fixture::new();
            let mut tickets = Vec::new();
            for step in steps {
                let turns: Vec<_> = f.session.active_turns().map(|r| r.turn.clone()).collect();
                match step {
                    Step::Request(agent, scope, wait) => {
                        let request = request(&format!("agent{agent}"), &scope);
                        if let Ok(Grant::Waiting(ticket)) = f.session.request_turn(request, wait) {
                            tickets.push(ticket);
                        }
                    }
                    Step::End(index) if !turns.is_empty() => {
                        f.session.abandon_turn(index.get(&turns), "").unwrap();
                    }
                    Step::Write(index, name) if !turns.is_empty() => {
                        let turn = index.get(&turns);
                        let allowed = f.session.governor.active.iter().any(|active| {
                            active.record.turn == *turn
                                && active.request.write.iter().any(|glob| glob.matches(&path(&name)))
                        });
                        let wrote = f.session.write_as(turn, &create(&name, "x")).is_ok();
                        prop_assert!(allowed || !wrote);
                    }
                    _ => {}
                }
                let active = &f.session.governor.active;
                for first in ["a", "b", "A"] {
                    for rest in ["", "/a", "/b", "/a/a", "/b/a", "/a/b", "/x/y"] {
                        let path = path(&format!("{first}{rest}"));
                        let holders = active.iter().filter(|turn| {
                            turn.request.write.iter().any(|glob| glob.matches(&path))
                        });
                        prop_assert!(holders.count() <= 1);
                    }
                }
            }
            // Nobody waits for ever.
            loop {
                let next = f.session.active_turns().next().map(|r| r.turn.clone());
                let Some(turn) = next else { break };
                f.session.abandon_turn(&turn, "").unwrap();
            }
            for ticket in tickets {
                prop_assert!(matches!(f.session.poll_turn(ticket), Ok(Some(Grant::Granted(_)))));
            }
        }
    }
}
