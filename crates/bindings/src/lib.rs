//! Types that cross the IPC boundary. `web/ipc` is generated from them.

mod agents;
mod appearance;
mod graph;
mod plugins;

use std::io;

use nomoji_index::{IndexError, MovePlan};
use nomoji_turn::{Actor, Highlight, Note, Op, RevertPlan, RevertStep, SessionError, TurnRecord};
use nomoji_vault::{Entry, EntryKind, VaultError, VaultPathError};
use serde::{Deserialize, Serialize};
use specta::Type;

pub use agents::*;
pub use appearance::*;
pub use graph::*;
pub use plugins::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct AppInfo {
    pub name: String,
    pub version: String,
}

impl AppInfo {
    pub fn current() -> Self {
        Self { name: "NOMOJI".to_owned(), version: env!("CARGO_PKG_VERSION").to_owned() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct VaultInfo {
    pub name: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct EntryInfo {
    pub path: String,
    pub folder: bool,
}

impl From<Entry> for EntryInfo {
    fn from(entry: Entry) -> Self {
        Self { path: entry.path.to_string(), folder: entry.kind == EntryKind::Folder }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct NoteContent {
    pub content: String,
    /// Identifies this content when saving over it.
    pub hash: String,
}

impl From<Note> for NoteContent {
    fn from(note: Note) -> Self {
        Self { content: note.content, hash: note.hash.to_string() }
    }
}

/// Text that could not be saved to its note.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Draft {
    pub path: String,
    pub content: String,
}

/// Part of a line of text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Part {
    pub text: String,
    /// Whether this part is what matched.
    pub matched: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Excerpt {
    /// Counted from 0.
    pub line: u32,
    pub parts: Vec<Part>,
}

/// The lines of a note that matched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct Mentions {
    pub path: String,
    pub excerpts: Vec<Excerpt>,
}

impl From<nomoji_index::Mentions> for Mentions {
    fn from(mentions: nomoji_index::Mentions) -> Self {
        let part = |part: nomoji_index::Part| Part { text: part.text, matched: part.matched };
        let excerpt = |excerpt: nomoji_index::Excerpt| Excerpt {
            line: count(excerpt.line),
            parts: excerpt.parts.into_iter().map(part).collect(),
        };
        let excerpts = mentions.excerpts.into_iter().map(excerpt).collect();
        Self { path: mentions.path.to_string(), excerpts }
    }
}

fn all(mentions: Vec<nomoji_index::Mentions>) -> Vec<Mentions> {
    mentions.into_iter().map(Into::into).collect()
}

fn count(number: usize) -> u32 {
    number.try_into().unwrap_or(u32::MAX)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct SearchResults {
    /// How many notes match. `notes` may hold fewer.
    pub total: u32,
    /// Best first.
    pub notes: Vec<Mentions>,
}

impl From<nomoji_index::SearchResults> for SearchResults {
    fn from(results: nomoji_index::SearchResults) -> Self {
        Self { total: count(results.total), notes: all(results.notes) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct Backlinks {
    /// How many notes link to it. `linked` may hold fewer.
    pub linked_notes: u32,
    pub linked: Vec<Mentions>,
    /// Notes that use its name without a link.
    pub unlinked: Vec<Mentions>,
}

impl From<nomoji_index::Backlinks> for Backlinks {
    fn from(found: nomoji_index::Backlinks) -> Self {
        Self {
            linked_notes: count(found.linked_notes),
            linked: all(found.linked),
            unlinked: all(found.unlinked),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct TagInfo {
    /// Without the `#`.
    pub name: String,
    /// How many notes have it.
    pub count: u32,
}

impl From<(String, usize)> for TagInfo {
    fn from((name, notes): (String, usize)) -> Self {
        Self { name, count: count(notes) }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LinkDestination {
    pub path: String,
    /// Counted from 0. `null` unless the link names part of the note.
    pub line: Option<u32>,
}

impl From<nomoji_index::Destination> for LinkDestination {
    fn from(found: nomoji_index::Destination) -> Self {
        Self { path: found.path.to_string(), line: found.line.map(count) }
    }
}

/// The links that a move would break.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct LinksToUpdate {
    pub links: u32,
    /// How many notes they are in.
    pub notes: u32,
}

impl From<MovePlan> for LinksToUpdate {
    fn from(plan: MovePlan) -> Self {
        Self { links: count(plan.links), notes: count(plan.edits.len()) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ActorKind {
    Human,
    Agent,
    External,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct ActorInfo {
    pub kind: ActorKind,
    /// Empty for `external`.
    pub id: String,
}

impl From<Actor> for ActorInfo {
    fn from(actor: Actor) -> Self {
        let (kind, id) = match actor {
            Actor::Human(id) => (ActorKind::Human, id),
            Actor::Agent(id) => (ActorKind::Agent, id),
            Actor::External => (ActorKind::External, String::new()),
        };
        Self { kind, id }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum TurnStatus {
    Requested,
    Granted,
    Active,
    Completed,
    Abandoned,
    Reverted,
}

impl From<nomoji_turn::TurnState> for TurnStatus {
    fn from(state: nomoji_turn::TurnState) -> Self {
        use nomoji_turn::TurnState as State;
        match state {
            State::Requested => Self::Requested,
            State::Granted => Self::Granted,
            State::Active => Self::Active,
            State::Completed => Self::Completed,
            State::Abandoned => Self::Abandoned,
            State::Reverted => Self::Reverted,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ChangeKind {
    Created,
    Modified,
    Renamed,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct FileChange {
    pub kind: ChangeKind,
    pub path: String,
    /// The earlier path, if it was renamed.
    pub from: Option<String>,
    /// A unified diff, where it is known and was asked for.
    pub diff: Option<String>,
}

impl From<nomoji_turn::Change> for FileChange {
    fn from(change: nomoji_turn::Change) -> Self {
        let kind = match change.op {
            Op::Created => ChangeKind::Created,
            Op::Modified => ChangeKind::Modified,
            Op::Renamed => ChangeKind::Renamed,
            Op::Deleted => ChangeKind::Deleted,
        };
        Self { kind, path: change.path, from: change.from, diff: change.diff }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct TurnInfo {
    pub id: String,
    pub actor: ActorInfo,
    pub status: TurnStatus,
    /// When it began and ended, as RFC 3339.
    pub started: String,
    pub completed: Option<String>,
    /// What an agent was asked to do.
    pub intent: Option<String>,
    /// Why it was abandoned.
    pub reason: Option<String>,
    /// The turn that this one undid.
    pub reverts: Option<String>,
    pub awaits_review: bool,
    /// The user's reply to it, if no agent has begun on that.
    pub reply: Option<String>,
    /// How many files it changed. `changes` may hold fewer.
    pub files: u32,
    pub changes: Vec<FileChange>,
}

impl TurnInfo {
    /// Holds no more than `limit` of its changes.
    pub fn new(
        mut record: TurnRecord,
        limit: usize,
        awaits_review: bool,
        reply: Option<String>,
    ) -> Self {
        let files = count(record.changes.len());
        record.changes.truncate(limit);
        Self {
            id: record.turn,
            actor: record.actor.into(),
            status: record.state.into(),
            started: record.started,
            completed: record.completed,
            intent: record.intent,
            reason: record.reason,
            reverts: record.reverts,
            awaits_review,
            reply,
            files,
            changes: record.changes.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct TurnPage {
    /// Newest first.
    pub turns: Vec<TurnInfo>,
    /// Whether there are older ones.
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct TurnDetails {
    pub turn: TurnInfo,
    /// Markdown with frontmatter.
    pub memo: Option<String>,
}

/// What reverting a turn would do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct RevertInfo {
    pub files: Vec<RevertFile>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub struct RevertFile {
    pub path: String,
    /// Identifies what it holds now. `null` if it is gone.
    pub current: Option<String>,
    /// Whether it cannot have its old name back.
    pub name_taken: bool,
    pub action: RevertAction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RevertAction {
    Nothing,
    Trash,
    Restore {
        to: String,
    },
    /// The user must choose.
    Conflict {
        conflict: ConflictKind,
        to: String,
        /// Whether there was a file before the turn.
        existed: bool,
        /// Empty if the two versions cannot be combined.
        chunks: Vec<MergeChunk>,
    },
    /// The earlier version was not kept.
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum ConflictKind {
    /// The turn's lines have changed since.
    Edited,
    /// The turn created the file, which has changed since.
    EditedSinceCreated,
    /// The file has been deleted since.
    Deleted,
    /// There is now another file there.
    Replaced,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MergeChunk {
    Merged { text: String },
    Conflict { now: String, after: String, before: String },
}

impl From<nomoji_turn::Chunk> for MergeChunk {
    fn from(chunk: nomoji_turn::Chunk) -> Self {
        match chunk {
            nomoji_turn::Chunk::Merged(text) => Self::Merged { text },
            nomoji_turn::Chunk::Conflict { ours, base, theirs } => {
                Self::Conflict { now: ours, after: base, before: theirs }
            }
        }
    }
}

impl From<RevertPlan> for RevertInfo {
    fn from(plan: RevertPlan) -> Self {
        let action = |step| match step {
            RevertStep::Nothing => RevertAction::Nothing,
            RevertStep::Trash => RevertAction::Trash,
            RevertStep::Restore { to, .. } => RevertAction::Restore { to: to.to_string() },
            RevertStep::Conflict { kind, to, earlier, chunks } => RevertAction::Conflict {
                conflict: match kind {
                    nomoji_turn::Conflict::Edited => ConflictKind::Edited,
                    nomoji_turn::Conflict::EditedSinceCreated => ConflictKind::EditedSinceCreated,
                    nomoji_turn::Conflict::Deleted => ConflictKind::Deleted,
                    nomoji_turn::Conflict::Replaced => ConflictKind::Replaced,
                },
                to: to.to_string(),
                existed: earlier.is_some(),
                chunks: chunks.into_iter().map(Into::into).collect(),
            },
            RevertStep::Unavailable => RevertAction::Unavailable,
        };
        let files = plan.files.into_iter().map(|file| RevertFile {
            path: file.path.to_string(),
            current: file.current.map(|hash| hash.to_string()),
            name_taken: file.name_taken,
            action: action(file.step),
        });
        Self { files: files.collect() }
    }
}

/// A file as it was in the [`RevertInfo`] that the user saw, and their choice if there is one.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
pub struct RevertChoice {
    pub path: String,
    pub current: Option<String>,
    pub resolution: Option<RevertResolution>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RevertResolution {
    /// Leave the file as it is.
    Keep,
    /// Make it as it was before the turn.
    Earlier,
    Text {
        text: String,
    },
}

impl From<RevertResolution> for nomoji_turn::Resolution {
    fn from(resolution: RevertResolution) -> Self {
        match resolution {
            RevertResolution::Keep => Self::Keep,
            RevertResolution::Earlier => Self::Earlier,
            RevertResolution::Text { text } => Self::Text(text),
        }
    }
}

/// Lines of a note that an agent wrote and the user has not reviewed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct HighlightInfo {
    pub actor: ActorInfo,
    /// The first line and the one after the last, counted from 0.
    pub lines: Vec<(u32, u32)>,
}

impl From<Highlight> for HighlightInfo {
    fn from(highlight: Highlight) -> Self {
        let lines = highlight.lines.into_iter().map(|range| (count(range.start), count(range.end)));
        Self { actor: highlight.actor.into(), lines: lines.collect() }
    }
}

/// Why a command failed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Type)]
pub struct IpcError {
    pub kind: IpcErrorKind,
    /// For people to read.
    pub message: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Type)]
#[serde(rename_all = "camelCase")]
pub enum IpcErrorKind {
    /// The file changed on disk since it was read.
    Stale,
    Exists,
    NotFound,
    /// Another actor is editing the note.
    LeaseHeld,
    NotText,
    InvalidPath,
    NoVault,
    /// Another NOMOJI process has the vault open.
    AlreadyOpen,
    /// The folder has so many files that the user should confirm opening it.
    LargeFolder,
    Cancelled,
    Other,
}

impl IpcError {
    pub fn no_vault() -> Self {
        Self { kind: IpcErrorKind::NoVault, message: "no vault is open".to_owned() }
    }

    pub fn large_folder() -> Self {
        Self {
            kind: IpcErrorKind::LargeFolder,
            message: "this folder has a lot of files".to_owned(),
        }
    }

    pub fn cancelled() -> Self {
        Self { kind: IpcErrorKind::Cancelled, message: "cancelled".to_owned() }
    }

    /// A vault is already being opened.
    pub fn opening() -> Self {
        let message = "a vault is already being opened".to_owned();
        Self { kind: IpcErrorKind::Other, message }
    }

    pub fn other(error: &impl ToString) -> Self {
        Self { kind: IpcErrorKind::Other, message: error.to_string() }
    }

    pub fn invalid(error: &impl ToString) -> Self {
        Self { kind: IpcErrorKind::InvalidPath, message: error.to_string() }
    }
}

impl From<VaultPathError> for IpcError {
    fn from(error: VaultPathError) -> Self {
        Self::invalid(&error)
    }
}

impl From<SessionError> for IpcError {
    fn from(error: SessionError) -> Self {
        let kind = match &error {
            SessionError::Vault(VaultError::Stale(_) | VaultError::Raced { .. }) => {
                IpcErrorKind::Stale
            }
            SessionError::Vault(VaultError::Exists(_)) => IpcErrorKind::Exists,
            SessionError::Vault(VaultError::Io(error))
                if error.kind() == io::ErrorKind::NotFound =>
            {
                IpcErrorKind::NotFound
            }
            SessionError::Vault(VaultError::Cancelled) => IpcErrorKind::Cancelled,
            SessionError::LeaseHeld { .. } => IpcErrorKind::LeaseHeld,
            SessionError::NotText(_) => IpcErrorKind::NotText,
            SessionError::AlreadyOpen => IpcErrorKind::AlreadyOpen,
            _ => IpcErrorKind::Other,
        };
        Self { kind, message: error.to_string() }
    }
}

impl From<IndexError> for IpcError {
    fn from(error: IndexError) -> Self {
        match error {
            IndexError::Vault(error) => error.into(),
            error @ IndexError::Search(_) => Self::other(&error),
        }
    }
}

impl From<VaultError> for IpcError {
    fn from(error: VaultError) -> Self {
        SessionError::from(error).into()
    }
}

#[cfg(test)]
mod tests {
    use nomoji_vault::VaultPath;

    use super::*;

    #[test]
    fn reports_the_workspace_version() {
        let info = AppInfo::current();
        assert_eq!(
            (info.name.as_str(), info.version.as_str()),
            ("NOMOJI", env!("CARGO_PKG_VERSION"))
        );
    }

    #[test]
    fn errors_keep_their_kind_and_message() {
        let path = VaultPath::new("a.md").unwrap();
        let error = IpcError::from(VaultError::Stale(path));
        assert_eq!(error.kind, IpcErrorKind::Stale);
        assert_eq!(error.message, "a.md changed on disk");
        let missing = VaultError::Io(io::ErrorKind::NotFound.into());
        assert_eq!(IpcError::from(missing).kind, IpcErrorKind::NotFound);
    }
}
