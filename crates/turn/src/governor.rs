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
use crate::review::removes_lines_of;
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
    #[error("agents can only use notes, and {0} is not one")]
    NotNote(VaultPath),
    #[error("there is no note called {0}")]
    NoSuchNote(VaultPath),
    #[error("too many changes are waiting for approval")]
    TooManyWaiting,
    #[error("nothing is waiting for approval as {0}")]
    NotWaiting(u64),
    #[error("the user said no{}", if .0.is_empty() { String::new() } else { format!(": {}", .0) })]
    Denied(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum Limit {
    #[error("{0} files")]
    Files(usize),
    #[error("{0} bytes")]
    Bytes(u64),
    #[error("{0} tokens")]
    Tokens(u64),
}

/// The most that a turn may do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Budget {
    pub files: usize,
    /// Counts all that is written, even if it is later replaced.
    pub bytes: u64,
    pub time: SignedDuration,
    /// For agents whose use of a model NOMOJI can count.
    pub tokens: Option<u64>,
}

/// What an agent needs the user's approval for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gates {
    /// Each turn as a whole.
    pub turns: bool,
    /// Deleting a note that its turn did not create.
    pub deletes: bool,
    /// Moving more than a few notes.
    pub moves: bool,
    /// Changing or removing lines that a human may have written.
    pub overwrites: bool,
}

impl Gates {
    pub const NONE: Self = Self { turns: false, deletes: false, moves: false, overwrites: false };
}

impl Default for Gates {
    fn default() -> Self {
        Self { turns: false, deletes: true, moves: true, overwrites: true }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnRequest {
    pub actor: Actor,
    /// What it may read, besides what it may write.
    pub read: Vec<Glob>,
    pub write: Vec<Glob>,
    pub intent: String,
    pub budget: Budget,
    pub gates: Gates,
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

/// What became of a change.
#[derive(Debug, Clone, PartialEq, Eq)]
#[must_use]
pub enum Wrote {
    /// Made, but these notes could not have their links updated.
    Done(Vec<VaultPath>),
    /// It needs the user's approval. Pass this to [`Session::poll_write`].
    Waiting(u64),
}

/// Something that the user has yet to decide.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub ticket: u64,
    pub actor: Actor,
    pub wants: Wants,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wants {
    Turn { scope: Vec<String>, intent: String },
    Change { turn: String, change: Change },
}

/// One thing an agent does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AgentWrite {
    Create {
        path: VaultPath,
        content: String,
    },
    Edit(Edit),
    /// `links` updates the notes that link to it, where the turn may. Those edits never need
    /// approval.
    Move {
        from: VaultPath,
        to: VaultPath,
        links: Vec<Edit>,
    },
    /// One of those edits.
    #[doc(hidden)]
    Relink(Edit),
    Delete {
        path: VaultPath,
    },
}

#[derive(Default)]
pub(crate) struct Governor {
    active: Vec<AgentTurn>,
    /// Oldest first.
    waiting: Vec<Waiting>,
    /// Requests that were granted or denied after waiting, until whoever asked hears of it.
    answered: Vec<(u64, Result<String, Refusal>)>,
    /// Changes that wait for approval.
    changes: Vec<WaitingChange>,
    /// Those that were decided, until whoever asked hears of it.
    decided: Vec<DecidedChange>,
    last_ticket: u64,
}

struct AgentTurn {
    request: TurnRequest,
    record: TurnRecord,
    deadline: ZonedDateTime,
    bytes: u64,
    tokens: u64,
    /// Since when changes have been waiting for approval. Its clock stops meanwhile.
    paused: Option<Timestamp>,
}

struct Waiting {
    ticket: u64,
    request: TurnRequest,
    /// It needs approval before it can even wait in line.
    unapproved: bool,
}

struct WaitingChange {
    ticket: u64,
    turn: String,
    write: AgentWrite,
    /// What it would do.
    step: Change,
}

struct DecidedChange {
    ticket: u64,
    turn: String,
    result: Result<Vec<VaultPath>, SessionError>,
}

/// A change that has been checked.
struct Prepared {
    before: TurnRecord,
    after: TurnRecord,
    step: Change,
    /// All that the turn will have written.
    bytes: u64,
}

/// How many notes an agent can move in a turn without approval.
const FEW_MOVES: usize = 3;
const MAX_WAITING: usize = 20;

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
        let waiting = self.governor.waiting.iter().filter(|w| !w.unapproved).map(|w| &w.request);
        let busy = active.chain(waiting).find_map(|held| Some((held, overlap(held, &request)?)));
        let unapproved = request.gates.turns;
        match busy {
            None if !unapproved => Ok(Grant::Granted(self.grant(request)?)),
            None => Ok(Grant::Waiting(self.wait(request, unapproved))),
            Some(_) if wait => Ok(Grant::Waiting(self.wait(request, unapproved))),
            Some((held, scope)) => {
                let (actor, scope) = (held.actor.clone(), scope.clone());
                Err(Refusal::ScopeBusy { actor, scope }.into())
            }
        }
    }

    fn wait(&mut self, request: TurnRequest, unapproved: bool) -> u64 {
        self.governor.last_ticket += 1;
        let ticket = self.governor.last_ticket;
        self.governor.waiting.push(Waiting { ticket, request, unapproved });
        if unapproved {
            self.history_version += 1;
        }
        ticket
    }

    /// Whether a request that was waiting has been granted. Fails if the user denied it. `None` if
    /// it was not waiting, or this has already said so.
    pub fn poll_turn(&mut self, ticket: u64) -> Result<Option<Grant>, SessionError> {
        self.tick()?;
        let answered = &mut self.governor.answered;
        if let Some(index) = answered.iter().position(|(other, _)| *other == ticket) {
            return Ok(Some(Grant::Granted(answered.remove(index).1?)));
        }
        let waiting = self.governor.waiting.iter().any(|waiting| waiting.ticket == ticket);
        Ok(waiting.then_some(Grant::Waiting(ticket)))
    }

    /// Withdraws a request that is waiting.
    pub fn cancel_request(&mut self, ticket: u64) -> Result<(), SessionError> {
        self.governor.waiting.retain(|waiting| waiting.ticket != ticket);
        self.history_version += 1;
        self.tick()
    }

    /// What the user has yet to decide, oldest first.
    pub fn approvals(&self) -> Vec<Approval> {
        let Governor { waiting, changes, .. } = &self.governor;
        let turns = waiting.iter().filter(|waiting| waiting.unapproved).map(|waiting| {
            let TurnRequest { actor, write, intent, .. } = &waiting.request;
            let scope = write.iter().map(ToString::to_string).collect();
            let wants = Wants::Turn { scope, intent: intent.clone() };
            Approval { ticket: waiting.ticket, actor: actor.clone(), wants }
        });
        let changes = changes.iter().filter_map(|waiting| {
            let active = &self.governor.active[self.agent_turn(&waiting.turn).ok()?];
            let wants = Wants::Change { turn: waiting.turn.clone(), change: waiting.step.clone() };
            Some(Approval { ticket: waiting.ticket, actor: active.request.actor.clone(), wants })
        });
        let mut all: Vec<_> = turns.chain(changes).collect();
        all.sort_by_key(|approval| approval.ticket);
        all
    }

    /// Approves what an agent asked for, and for a change, any others like it in its turn if `all`.
    /// Fails if the human is editing the note. It can then be approved later.
    pub fn approve(&mut self, ticket: u64, all: bool) -> Result<(), SessionError> {
        self.tick()?;
        if let Some(waiting) = self.governor.waiting.iter_mut().find(|w| w.ticket == ticket) {
            waiting.unapproved = false;
            self.history_version += 1;
            return self.tick();
        }
        let index = self.waiting_change(ticket)?;
        let WaitingChange { turn, write, step, .. } = &self.governor.changes[index];
        let (turn, write, step) = (turn.clone(), write.clone(), step.clone());
        let result = self.make_approved(&turn, &write, &step);
        if matches!(result, Err(SessionError::LeaseHeld { .. })) {
            return result.map(drop);
        }
        if all {
            let active = self.agent_turn(&turn)?;
            let gates = &mut self.governor.active[active].request.gates;
            match write {
                AgentWrite::Delete { .. } => gates.deletes = false,
                AgentWrite::Move { .. } => gates.moves = false,
                _ => gates.overwrites = false,
            }
        }
        // The agent hears of it, and the user sees that nothing happened.
        self.decide(index, result);
        Ok(())
    }

    /// Denies what an agent asked for.
    pub fn deny(&mut self, ticket: u64, reason: &str) -> Result<(), SessionError> {
        self.tick()?;
        let denied = Refusal::Denied(reason.trim().to_owned());
        let Governor { waiting, answered, .. } = &mut self.governor;
        if let Some(index) = waiting.iter().position(|w| w.ticket == ticket && w.unapproved) {
            waiting.remove(index);
            answered.push((ticket, Err(denied)));
            self.history_version += 1;
            return Ok(());
        }
        let index = self.waiting_change(ticket)?;
        self.decide(index, Err(denied.into()));
        Ok(())
    }

    fn waiting_change(&self, ticket: u64) -> Result<usize, SessionError> {
        let found = self.governor.changes.iter().position(|waiting| waiting.ticket == ticket);
        found.ok_or_else(|| Refusal::NotWaiting(ticket).into())
    }

    fn decide(&mut self, index: usize, result: Result<Vec<VaultPath>, SessionError>) {
        let now = (self.clock)().timestamp();
        let WaitingChange { ticket, turn, .. } = self.governor.changes.remove(index);
        let more = self.governor.changes.iter().any(|waiting| waiting.turn == turn);
        if !more
            && let Some(active) = self.governor.active.iter_mut().find(|t| t.record.turn == turn)
            && let Some(paused) = active.paused.take()
        {
            let waited = now.duration_since(paused).max(SignedDuration::ZERO);
            active.deadline = later(&active.deadline, waited);
        }
        self.governor.decided.push(DecidedChange { ticket, turn, result });
        self.history_version += 1;
    }

    /// Whether a change that was waiting has been made. Fails if it was denied, or could not be
    /// made.
    pub fn poll_write(&mut self, ticket: u64) -> Result<Wrote, SessionError> {
        self.tick()?;
        if let Some(index) = self.governor.decided.iter().position(|d| d.ticket == ticket) {
            return self.governor.decided.remove(index).result.map(Wrote::Done);
        }
        self.waiting_change(ticket).map(|_| Wrote::Waiting(ticket))
    }

    /// Counts a model's use by a turn. Fails once it has used more than it may.
    pub fn spend_tokens(&mut self, turn: &str, tokens: u64) -> Result<(), SessionError> {
        let index = self.agent_turn(turn)?;
        let active = &mut self.governor.active[index];
        active.tokens = active.tokens.saturating_add(tokens);
        match active.request.budget.tokens {
            Some(most) if active.tokens > most => {
                Err(Refusal::OverBudget(Limit::Tokens(most)).into())
            }
            _ => Ok(()),
        }
    }

    /// The agents' turns that have not ended.
    pub fn active_turns(&self) -> impl Iterator<Item = &TurnRecord> {
        self.governor.active.iter().map(|turn| &turn.record)
    }

    /// Ends the turns that are out of time, and grants those that can now begin. Call regularly.
    pub fn tick(&mut self) -> Result<(), SessionError> {
        let now = (self.clock)();
        let late = |turn: &&AgentTurn| {
            turn.paused.is_none() && now.timestamp() >= turn.deadline.timestamp()
        };
        let late: Vec<_> =
            self.governor.active.iter().filter(late).map(|turn| turn.record.turn.clone()).collect();
        for turn in late {
            self.end_agent_turn(&turn, TurnState::Abandoned, Some("It ran out of time."))?;
        }
        let mut index = 0;
        while let Some(Waiting { ticket, request, unapproved }) = self.governor.waiting.get(index) {
            let ahead = self.governor.waiting[..index].iter().filter(|w| !w.unapproved);
            let ahead = ahead.map(|waiting| &waiting.request);
            let active = self.governor.active.iter().map(|turn| &turn.request);
            if *unapproved || active.chain(ahead).any(|held| overlap(held, request).is_some()) {
                index += 1;
                continue;
            }
            let (ticket, request) = (*ticket, request.clone());
            let turn = self.grant(request)?;
            self.governor.waiting.remove(index);
            self.governor.answered.push((ticket, Ok(turn)));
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
        let deadline = later(&now, request.budget.time);
        let id = record.turn.clone();
        self.store(&record)?;
        self.governor.active.push(AgentTurn {
            request,
            record,
            deadline,
            bytes: 0,
            tokens: 0,
            paused: None,
        });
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
        self.check_note(path)?;
        let TurnRequest { read, write, .. } = &self.governor.active[self.agent_turn(turn)?].request;
        match read.iter().chain(write).any(|glob| glob.matches(path)) {
            true => Ok(()),
            false => Err(Refusal::OutOfScope(path.clone()).into()),
        }
    }

    /// Makes a change as part of an agent's turn, or has it wait for approval.
    pub fn write_as(&mut self, turn: &str, write: &AgentWrite) -> Result<Wrote, SessionError> {
        self.tick()?;
        let index = self.agent_turn(turn)?;
        let prepared = self.prepare(index, write)?;
        if self.needs_approval(index, write, &prepared)? {
            let waiting = self.governor.changes.iter().filter(|waiting| waiting.turn == turn);
            if waiting.count() >= MAX_WAITING {
                return Err(Refusal::TooManyWaiting.into());
            }
            self.governor.last_ticket += 1;
            let ticket = self.governor.last_ticket;
            let (turn, write, step) = (turn.to_owned(), write.clone(), prepared.step);
            self.governor.changes.push(WaitingChange { ticket, turn, write, step });
            let now = (self.clock)().timestamp();
            self.governor.active[index].paused.get_or_insert(now);
            self.history_version += 1;
            return Ok(Wrote::Waiting(ticket));
        }
        Ok(Wrote::Done(self.make(index, write, prepared)?))
    }

    fn make_approved(
        &mut self,
        turn: &str,
        write: &AgentWrite,
        step: &Change,
    ) -> Result<Vec<VaultPath>, SessionError> {
        let index = self.agent_turn(turn)?;
        let prepared = self.prepare(index, write)?;
        // The user approved what they saw.
        if prepared.step != *step {
            return Err(VaultError::Stale(write.paths()[0].clone()).into());
        }
        self.make(index, write, prepared)
    }

    fn needs_approval(
        &mut self,
        index: usize,
        write: &AgentWrite,
        Prepared { before, after, step, .. }: &Prepared,
    ) -> Result<bool, SessionError> {
        let gates = self.governor.active[index].request.gates;
        Ok(match write {
            AgentWrite::Create { .. } | AgentWrite::Relink(_) => false,
            AgentWrite::Delete { path } => {
                let created = position(before, path)
                    .is_some_and(|index| before.changes[index].op == Op::Created);
                gates.deletes && !created
            }
            AgentWrite::Move { .. } => {
                let moved = |record: &TurnRecord| {
                    record.changes.iter().filter(|change| change.op == Op::Renamed).count()
                };
                gates.moves && moved(after) > FEW_MOVES && moved(after) > moved(before)
            }
            AgentWrite::Edit(Edit { path, content, .. }) => {
                gates.overwrites
                    && step.before != step.after
                    && self.overwrites(before, path, content)?
            }
        })
    }

    /// Whether `content` would change or remove lines that a human may have written: any that
    /// were there before the turn, unless only agents have ever written to the note.
    fn overwrites(
        &mut self,
        turn: &TurnRecord,
        path: &VaultPath,
        content: &str,
    ) -> Result<bool, SessionError> {
        let current = self.vault.read(path)?;
        let current = String::from_utf8_lossy(&current);
        let original = match position(turn, path).map(|index| &turn.changes[index]) {
            Some(Change { op: Op::Created, .. }) => return Ok(false),
            Some(Change { before: Some(before), .. }) => self.kept(&before.sha256),
            _ => None,
        };
        // If the original is not known, all that is there now counts.
        let original = original.map(|bytes| String::from_utf8_lossy(&bytes).into_owned());
        if !removes_lines_of(original.as_deref().unwrap_or(&current), &current, content) {
            return Ok(false);
        }
        // Whether the turns go all the way back to one that created this very note.
        let mut name = path.to_string();
        let mut created = false;
        let turns = self.turns_of(path)?;
        for turn in &turns {
            let Some(change) = turn.changes.iter().find(|change| change.path == name) else {
                break;
            };
            created = change.op == Op::Created && turn.reverts.is_none();
            if let Some(from) = &change.from {
                name.clone_from(from);
            }
        }
        Ok(!(created && turns.iter().all(|turn| matches!(turn.actor, Actor::Agent(_)))))
    }

    /// Checks a change, and works out what it would do.
    fn prepare(&mut self, index: usize, write: &AgentWrite) -> Result<Prepared, SessionError> {
        self.record_outside()?;
        let paths = write.paths();
        for path in &paths {
            self.check_agent_write(index, path)?;
        }
        // On some disks other spellings lead to the same note, past checks of its name.
        let existing = match write {
            AgentWrite::Create { .. } => None,
            _ => paths.first(),
        };
        if let Some(path) = existing
            && self.vault.find(path).is_none()
        {
            return Err(Refusal::NoSuchNote((*path).clone()).into());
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
            AgentWrite::Edit(Edit { path, expected, content })
            | AgentWrite::Relink(Edit { path, expected, content }) => {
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
            AgentWrite::Move { from, to, .. } => {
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

        Ok(Prepared { before, after, step, bytes })
    }

    /// Makes a change that has been checked. Returns the notes whose links should have been updated
    /// but were not.
    fn make(
        &mut self,
        index: usize,
        write: &AgentWrite,
        prepared: Prepared,
    ) -> Result<Vec<VaultPath>, SessionError> {
        self.make_one(index, write, prepared)?;
        let mut skipped = Vec::new();
        if let AgentWrite::Move { from, to, links } = write {
            for edit in links {
                let mut edit = edit.clone();
                if edit.path == *from {
                    edit.path.clone_from(to);
                }
                let path = edit.path.clone();
                let edit = AgentWrite::Relink(edit);
                // The move is done, so whatever goes wrong here must not seem to undo it.
                let done = self
                    .prepare(index, &edit)
                    .and_then(|prepared| self.make_one(index, &edit, prepared));
                if done.is_err() {
                    skipped.push(path);
                }
            }
        }
        Ok(skipped)
    }

    fn make_one(
        &mut self,
        index: usize,
        write: &AgentWrite,
        Prepared { before, after, step, bytes }: Prepared,
    ) -> Result<(), SessionError> {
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
        self.changed.extend(write.paths().into_iter().cloned());
        self.end_step()
    }

    fn check_agent_write(&mut self, index: usize, path: &VaultPath) -> Result<(), SessionError> {
        self.check_note(path)?;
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

    /// Fails unless an agent may know of `path` at all. Hidden files can be programs' settings, and
    /// some of those make programs run.
    pub fn check_note(&self, path: &VaultPath) -> Result<(), SessionError> {
        if !path.is_note() || path.is_hidden() {
            return Err(Refusal::NotNote(path.clone()).into());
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
            AgentWrite::Edit(Edit { path, expected, content })
            | AgentWrite::Relink(Edit { path, expected, content }) => {
                self.vault.replace(path, content.as_bytes(), *expected)?;
                self.base.put(&self.vault, path, content.as_bytes());
            }
            AgentWrite::Move { from, to, .. } => {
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
        self.governor.changes.retain(|waiting| waiting.turn != id);
        self.governor.decided.retain(|decided| decided.turn != id);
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

impl AgentWrite {
    /// The notes that this changes, besides those with links to update.
    pub fn paths(&self) -> Vec<&VaultPath> {
        match self {
            Self::Create { path, .. } | Self::Delete { path } => vec![path],
            Self::Edit(Edit { path, .. }) | Self::Relink(Edit { path, .. }) => vec![path],
            Self::Move { from, to, .. } => vec![from, to],
        }
    }
}

fn later(time: &ZonedDateTime, by: SignedDuration) -> ZonedDateTime {
    // This much time is as good as forever.
    time.checked_add(by).unwrap_or_else(|_| Timestamp::MAX.to_zoned_datetime(TimeZone::UTC))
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
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::Path;

    use proptest::prelude::*;

    use super::*;

    struct Fixture {
        dir: tempfile::TempDir,
        session: Session,
    }

    const BUDGET: Budget =
        Budget { files: 10, bytes: 1000, time: SignedDuration::from_hours(1), tokens: None };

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
            gates: Gates::NONE,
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
        AgentWrite::Move { from: path(from), to: path(to), links: Vec::new() }
    }

    fn delete(name: &str) -> AgentWrite {
        AgentWrite::Delete { path: path(name) }
    }

    #[test]
    fn knows_what_agents_last_changed() {
        let mut fixture = Fixture::new();
        for name in ["a.md", "b.md", "mine.md"] {
            fixture.session.create_note(&path(name), "").unwrap();
        }
        let writes = [
            vec![edit("a.md", "", "1"), edit("b.md", "", "1"), create("gone.md", "")],
            vec![edit("a.md", "1", "2")],
        ];
        let mut turns = Vec::new();
        for (agent, writes) in ["one", "two"].into_iter().zip(writes) {
            let turn = fixture.start(request(agent, "**"));
            for write in &writes {
                let wrote = fixture.session.write_as(&turn, write).unwrap();
                assert_eq!(wrote, crate::Wrote::Done(Vec::new()));
            }
            let memo = Memo { body: "Done".into(), ..Memo::default() };
            fixture.session.complete_turn(&turn, &memo).unwrap();
            turns.push(turn);
        }
        fixture.session.move_entry(&path("b.md"), &path("moved.md"), &[]).unwrap();
        fixture.session.create_note(&path("b.md"), "").unwrap();
        fixture.session.trash_entry(&path("gone.md")).unwrap();
        let mut check = |expected: &[(&str, &str)], revert: &str| {
            let found = fixture.session.agent_touches().unwrap();
            let found: Vec<_> =
                found.iter().map(|(path, turn)| (path.clone(), turn.actor.to_string())).collect();
            let expected: Vec<_> = expected
                .iter()
                .map(|(path, actor)| ((*path).to_owned(), (*actor).to_owned()))
                .collect();
            assert_eq!(found, expected);
            let plan = fixture.session.plan_revert(revert).unwrap();
            let seen: Vec<_> =
                plan.files.iter().map(|file| (file.path.clone(), file.current)).collect();
            fixture.session.revert(revert, &seen, &BTreeMap::new()).unwrap();
        };
        check(&[("a.md", "agent:two"), ("moved.md", "agent:one")], &turns[1]);
        check(&[("a.md", "agent:one"), ("moved.md", "agent:one")], &turns[0]);
        assert_eq!(fixture.session.agent_touches().unwrap(), BTreeMap::new());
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
            assert_eq!(self.session.write_as(turn, write).unwrap(), Wrote::Done(Vec::new()));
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
        let budget =
            Budget { files: 2, bytes: 10, time: SignedDuration::from_hours(1), tokens: None };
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

    fn gated(agent: &str, scope: &str) -> TurnRequest {
        TurnRequest { gates: Gates::default(), ..request(agent, scope) }
    }

    impl Fixture {
        fn ask(&mut self, turn: &str, write: &AgentWrite) -> u64 {
            match self.session.write_as(turn, write).unwrap() {
                Wrote::Waiting(ticket) => ticket,
                Wrote::Done(_) => panic!("done: {write:?}"),
            }
        }

        fn poll(&mut self, ticket: u64) -> Result<Wrote, String> {
            self.session.poll_write(ticket).map_err(|error| error.to_string())
        }
    }

    #[test]
    fn agents_reach_only_notes_by_their_own_names() {
        let mut f = Fixture::new();
        f.session.create_note(&path("Note.md"), "x").unwrap();
        f.session.create_note(&path("Open.md"), "x").unwrap();
        f.session.open_note(&path("Open.md")).unwrap();
        fs::write(f.dir.path().join("image.png"), "x").unwrap();
        let turn = f.start(request("a", "**"));
        for write in [
            create(".git/hooks/pre-commit", ""),
            create(".git/hooks/x.md", ""),
            create("run.sh", ""),
            delete("image.png"),
            rename("Note.md", "note.sh"),
        ] {
            assert!(matches!(f.refusal(&turn, &write), Refusal::NotNote(_)), "{write:?}");
        }
        for name in [".env", ".obsidian/x.md", "image.png"] {
            assert!(f.session.check_readable(&turn, &path(name)).is_err(), "{name}");
        }
        let refusal = f.refusal(&turn, &edit("note.md", "x", "y"));
        assert_eq!(refusal, Refusal::NoSuchNote(path("note.md")));
        let error = f.session.write_as(&turn, &edit("open.md", "x", "y")).unwrap_err();
        assert!(matches!(error, SessionError::LeaseHeld { .. }));
    }

    #[test]
    fn destructive_changes_wait_for_approval() {
        let mut f = Fixture::new();
        f.session.create_note(&path("a.md"), "one\ntwo\n").unwrap();
        f.session.create_note(&path("b.md"), "b").unwrap();
        let turn = f.start(gated("a", "**"));
        // Only adds.
        f.write(&turn, &edit("a.md", "one\ntwo\n", "zero\none\ntwo\nthree\n"));
        // Changes what the turn itself wrote.
        f.write(&turn, &edit("a.md", "zero\none\ntwo\nthree\n", "one\ntwo\n3\n"));
        let ticket = f.ask(&turn, &edit("a.md", "one\ntwo\n3\n", "one\n3\n"));
        let delete_b = f.ask(&turn, &delete("b.md"));
        assert_eq!(f.poll(ticket), Ok(Wrote::Waiting(ticket)));
        let waiting: Vec<_> = f.session.approvals().iter().map(|a| a.ticket).collect();
        assert_eq!(waiting, [ticket, delete_b]);

        f.session.approve(ticket, false).unwrap();
        assert_eq!(f.poll(ticket), Ok(Wrote::Done(Vec::new())));
        assert!(f.poll(ticket).is_err());
        assert_eq!(fs::read_to_string(f.dir.path().join("a.md")).unwrap(), "one\n3\n");
        f.session.deny(delete_b, "I need it").unwrap();
        assert_eq!(f.poll(delete_b), Err("the user said no: I need it".into()));
        assert!(f.dir.path().join("b.md").exists());

        // Its own notes are its own to change.
        f.write(&turn, &create("c.md", "c"));
        f.write(&turn, &edit("c.md", "c", "d"));
        f.write(&turn, &delete("c.md"));

        let one = f.ask(&turn, &edit("a.md", "one\n3\n", "3\n"));
        f.session.approve(one, true).unwrap();
        f.write(&turn, &edit("a.md", "3\n", "4\n"));
        f.ask(&turn, &delete("b.md"));
        f.session.abandon_turn(&turn, "").unwrap();
        assert_eq!(f.session.approvals(), []);
        assert!(f.dir.path().join("b.md").exists());
    }

    #[test]
    fn only_what_agents_alone_wrote_is_theirs_to_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        // From before NOMOJI, so nothing says who wrote it.
        fs::write(dir.path().join("a.md"), "one\n").unwrap();
        let session = Session::open_with_trash(dir.path(), remove).unwrap();
        let mut f = Fixture { dir, session };
        let turn = f.start(gated("a", "**"));
        f.write(&turn, &create("b.md", "b\n"));
        f.write(&turn, &edit("a.md", "one\n", "one\ntwo\n"));
        f.ask(&turn, &edit("a.md", "one\ntwo\n", "two\n"));
        f.session.abandon_turn(&turn, "").unwrap();
        // In a later turn too.
        let turn = f.start(gated("a", "**"));
        f.ask(&turn, &edit("a.md", "one\ntwo\n", "two\n"));
        f.write(&turn, &rename("b.md", "c.md"));
        f.write(&turn, &edit("c.md", "b\n", "c\n"));
        f.session.abandon_turn(&turn, "").unwrap();
        // Until a human writes in it.
        let turn = f.start(gated("a", "**"));
        f.write(&turn, &edit("c.md", "c\n", "d\n"));
        f.session.abandon_turn(&turn, "").unwrap();
        fs::write(f.dir.path().join("c.md"), "d\nmine\n").unwrap();
        f.session.sync().unwrap();
        let turn = f.start(gated("a", "**"));
        f.ask(&turn, &edit("c.md", "d\nmine\n", "d\n"));
    }

    #[test]
    fn many_moves_wait_for_approval() {
        let mut f = Fixture::new();
        for index in 0..6 {
            f.session.create_note(&path(&format!("{index}.md")), "x").unwrap();
        }
        let turn = f.start(gated("a", "**"));
        let to = |index| rename(&format!("{index}.md"), &format!("x/{index}.md"));
        for index in 0..FEW_MOVES {
            f.write(&turn, &to(index));
        }
        f.ask(&turn, &to(FEW_MOVES));
    }

    #[test]
    fn a_move_updates_links_where_it_may() {
        let mut f = Fixture::new();
        for name in ["a.md", "b.md", "open.md"] {
            f.session.create_note(&path(name), "x").unwrap();
        }
        f.session.open_note(&path("open.md")).unwrap();
        let turn = f.start(gated("a", "**"));
        let links = ["a.md", "b.md", "open.md"].map(|name| match edit(name, "x", "y") {
            AgentWrite::Edit(edit) => edit,
            _ => unreachable!(),
        });
        let (from, to) = (path("a.md"), path("c.md"));
        let write = AgentWrite::Move { from, to, links: links.to_vec() };
        let skipped = vec![path("open.md")];
        assert_eq!(f.session.write_as(&turn, &write).unwrap(), Wrote::Done(skipped));
        for (name, text) in [("c.md", "y"), ("b.md", "y"), ("open.md", "x")] {
            assert_eq!(fs::read_to_string(f.dir.path().join(name)).unwrap(), text);
        }
    }

    #[test]
    fn what_was_approved_is_what_happens() {
        let mut f = Fixture::new();
        f.session.create_note(&path("a.md"), "one").unwrap();
        let turn = f.start(gated("a", "**"));
        let ticket = f.ask(&turn, &delete("a.md"));
        // The human has it open, so it must wait.
        let note = f.session.open_note(&path("a.md")).unwrap();
        let error = f.session.approve(ticket, false).unwrap_err();
        assert!(matches!(error, SessionError::LeaseHeld { .. }));
        assert_eq!(f.poll(ticket), Ok(Wrote::Waiting(ticket)));
        // Then it changes, so this is no longer what was asked.
        f.session.save_note(&path("a.md"), "two", note.hash).unwrap();
        f.session.close_note(&path("a.md")).unwrap();
        f.session.approve(ticket, false).unwrap();
        assert!(f.poll(ticket).is_err());
        assert_eq!(fs::read_to_string(f.dir.path().join("a.md")).unwrap(), "two");
        assert!(f.session.approve(ticket, false).is_err());
    }

    #[test]
    fn turns_can_need_approval_and_hold_nothing_until_then() {
        let mut f = Fixture::new();
        let gates = Gates { turns: true, ..Gates::NONE };
        let ask = |f: &mut Fixture, scope| {
            let request = TurnRequest { gates, ..request("a", scope) };
            match f.session.request_turn(request, false).unwrap() {
                Grant::Waiting(ticket) => ticket,
                Grant::Granted(_) => panic!("granted"),
            }
        };
        let (first, second) = (ask(&mut f, "x/**"), ask(&mut f, "y/**"));
        assert!(matches!(f.session.approvals()[0].wants, Wants::Turn { .. }));
        let other = f.start(request("b", "x/**"));
        f.session.approve(first, false).unwrap();
        assert_eq!(f.session.poll_turn(first).unwrap(), Some(Grant::Waiting(first)));
        f.session.abandon_turn(&other, "").unwrap();
        assert!(matches!(f.session.poll_turn(first).unwrap(), Some(Grant::Granted(_))));
        f.session.deny(second, "").unwrap();
        let error = f.session.poll_turn(second).unwrap_err();
        assert_eq!(error.to_string(), "the user said no");
        assert_eq!(f.session.poll_turn(second).unwrap(), None);
    }

    #[test]
    fn a_turns_clock_stops_while_it_waits_for_approval() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicI64, Ordering};
        let mut f = Fixture::new();
        let minutes = Arc::new(AtomicI64::new(0));
        let (start, now) = (ZonedDateTime::now(), minutes.clone());
        f.session.clock = Box::new(move || {
            start.checked_add(SignedDuration::from_mins(now.load(Ordering::Relaxed))).unwrap()
        });
        f.session.create_note(&path("a.md"), "one").unwrap();
        let turn = f.start(gated("a", "**"));
        minutes.store(50, Ordering::Relaxed);
        let ticket = f.ask(&turn, &delete("a.md"));
        minutes.store(500, Ordering::Relaxed);
        f.session.deny(ticket, "").unwrap();
        minutes.store(509, Ordering::Relaxed);
        f.write(&turn, &create("b.md", ""));
        minutes.store(511, Ordering::Relaxed);
        assert!(matches!(f.refusal(&turn, &create("c.md", "")), Refusal::NotActive(_)));
    }

    #[test]
    fn tokens_are_counted() {
        let mut f = Fixture::new();
        let budget = Budget { tokens: Some(10), ..BUDGET };
        let turn = f.start(TurnRequest { budget, ..request("a", "**") });
        f.session.spend_tokens(&turn, 10).unwrap();
        let error = f.session.spend_tokens(&turn, 1).unwrap_err();
        assert_eq!(error.to_string(), "this would go over the turn's limit of 10 tokens");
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
