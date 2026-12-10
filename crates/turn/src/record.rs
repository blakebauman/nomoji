//! Change records, as specified in `docs/spec/turns.md`.

use std::time::{Duration, SystemTime};

use jiff::{Timestamp, ZonedDateTime, tz::TimeZone};
use nomoji_vault::{ContentHash, VaultPath};
use serde::{Deserialize, Serialize};
use similar::TextDiff;
use thiserror::Error;
use ulid::Ulid;

use crate::{Actor, TurnState};

/// The version of the format this build reads and writes.
pub const FORMAT: u32 = 1;

pub(crate) const EXTENSION: &str = ".changes.json";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnRecord {
    pub format: u32,
    pub turn: String,
    pub actor: Actor,
    pub scope: Vec<String>,
    pub state: TurnState,
    pub started: String,
    pub completed: Option<String>,
    /// The turn that this one undoes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reverts: Option<String>,
    /// What an agent was asked to do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intent: Option<String>,
    /// The turn that the user replied to with this intent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replies_to: Option<String>,
    /// Why it was abandoned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub changes: Vec<Change>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    pub op: Op,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    pub before: Option<FileVersion>,
    pub after: Option<FileVersion>,
    pub diff: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Op {
    Created,
    Modified,
    Renamed,
    Deleted,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileVersion {
    pub sha256: String,
    pub bytes: u64,
}

#[derive(Debug, Error)]
pub enum RecordError {
    #[error("this change record uses format {0}, which this version of NOMOJI cannot read")]
    UnknownFormat(u32),
    #[error("this change record is not valid")]
    Invalid(#[from] serde_json::Error),
}

impl TurnRecord {
    /// `previous` keeps ids in order even when the clock repeats or goes back.
    pub(crate) fn start(actor: Actor, now: &ZonedDateTime, previous: Option<Ulid>) -> Self {
        let time = SystemTime::try_from(now.timestamp()).unwrap_or_else(|_| SystemTime::now());
        let mut turn = Ulid::from_datetime(time);
        if let Some(previous) = previous.filter(|previous| turn <= *previous) {
            turn = previous.increment().unwrap_or(turn);
        }
        Self {
            format: FORMAT,
            turn: turn.to_string(),
            actor,
            scope: Vec::new(),
            state: TurnState::Active,
            started: format_time(now),
            completed: None,
            reverts: None,
            intent: None,
            replies_to: None,
            reason: None,
            changes: Vec::new(),
        }
    }

    pub fn parse(json: &[u8]) -> Result<Self, RecordError> {
        #[derive(Deserialize)]
        struct Header {
            format: u32,
        }
        match serde_json::from_slice::<Header>(json)?.format {
            FORMAT => Ok(serde_json::from_slice(json)?),
            format => Err(RecordError::UnknownFormat(format)),
        }
    }

    pub(crate) fn to_json(&self) -> Result<Vec<u8>, serde_json::Error> {
        let mut json = serde_json::to_vec_pretty(self)?;
        json.push(b'\n');
        Ok(json)
    }

    /// Where the record is stored within `.nomoji/`.
    pub(crate) fn file_name(&self) -> String {
        Self::file_name_of(&self.turn)
    }

    pub(crate) fn memo_name(&self) -> String {
        Self::file_name_of(&self.turn).replace(EXTENSION, ".md")
    }

    pub(crate) fn file_name_of(turn: &str) -> String {
        let month = Ulid::from_string(turn)
            .ok()
            .and_then(|id| i64::try_from(id.timestamp_ms()).ok())
            .and_then(|ms| Timestamp::from_millisecond(ms).ok())
            .unwrap_or_default()
            .to_zoned_datetime(TimeZone::UTC)
            .strftime("%Y/%m");
        format!("turns/{month}/{turn}{EXTENSION}")
    }

    /// Replaces any change to the same path.
    pub(crate) fn set_change(&mut self, change: Change) {
        for path in change.from.iter().chain([&change.path]) {
            if !self.scope.contains(path) {
                self.scope.push(path.clone());
            }
        }
        match self.changes.iter_mut().find(|existing| existing.path == change.path) {
            Some(existing) => *existing = change,
            None => self.changes.push(change),
        }
    }
}

impl Change {
    pub(crate) fn created(path: &VaultPath, after: &[u8]) -> Self {
        Self::new(Op::Created, path, None, Some((FileVersion::of(after), Some(after))))
    }

    pub(crate) fn modified(path: &VaultPath, before: &[u8], after: &[u8]) -> Self {
        Self::modified_from(path, (FileVersion::of(before), Some(before)), after)
    }

    /// As `modified`, for when the earlier content may be unknown.
    pub(crate) fn modified_from(path: &VaultPath, before: Side<'_>, after: &[u8]) -> Self {
        let after = (FileVersion::of(after), Some(after));
        Self::new(Op::Modified, path, Some(before), Some(after))
    }

    pub(crate) fn renamed(from: &VaultPath, to: &VaultPath, version: FileVersion) -> Self {
        Self {
            op: Op::Renamed,
            path: to.to_string(),
            from: Some(from.to_string()),
            before: Some(version.clone()),
            after: Some(version),
            diff: Some(String::new()),
        }
    }

    pub(crate) fn renamed_and_modified(
        from: &VaultPath,
        to: &VaultPath,
        before: &[u8],
        after: &[u8],
    ) -> Self {
        let from = Some(from.to_string());
        Self { op: Op::Renamed, from, ..Self::modified(to, before, after) }
    }

    pub(crate) fn deleted(path: &VaultPath, before: Side<'_>) -> Self {
        Self::new(Op::Deleted, path, Some(before), None)
    }

    fn new(op: Op, path: &VaultPath, before: Option<Side<'_>>, after: Option<Side<'_>>) -> Self {
        // No file at all is empty content; a file of unknown content has no diff.
        let content = |side: &Option<Side<'_>>| match side {
            None => Some(Vec::new()),
            Some((_, content)) => content.map(<[u8]>::to_vec),
        };
        let diff = match (content(&before), content(&after)) {
            (Some(before), Some(after)) => diff(&before, &after),
            _ => None,
        };
        Self {
            op,
            path: path.to_string(),
            from: None,
            before: before.map(|(version, _)| version),
            after: after.map(|(version, _)| version),
            diff,
        }
    }
}

/// A file's version, and its content if known.
pub(crate) type Side<'a> = (FileVersion, Option<&'a [u8]>);

impl FileVersion {
    pub(crate) fn of(bytes: &[u8]) -> Self {
        Self { sha256: ContentHash::of(bytes).to_string(), bytes: bytes.len() as u64 }
    }
}

pub(crate) fn format_time(time: &ZonedDateTime) -> String {
    time.strftime("%Y-%m-%dT%H:%M:%S%:z").to_string()
}

fn diff(before: &[u8], after: &[u8]) -> Option<String> {
    let before = std::str::from_utf8(before).ok()?;
    let after = std::str::from_utf8(after).ok()?;
    // Split only on `\n`. A lone `\r` is not a line ending in a unified diff.
    let before: Vec<&str> = before.split_inclusive('\n').collect();
    let after: Vec<&str> = after.split_inclusive('\n').collect();
    let diff = TextDiff::configure()
        .newline_terminated(true)
        // Past this the diff is still correct, but may not be the shortest.
        .timeout(Duration::from_millis(250))
        .diff_slices(&before, &after);
    Some(diff.unified_diff().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diffs_keep_line_endings_and_missing_newlines() {
        assert_eq!(
            diff(b"a\r\nb\rc\nend", b"a\r\nb\rd\nend").unwrap(),
            "@@ -1,3 +1,3 @@\n a\r\n-b\rc\n+b\rd\n end\n\\ No newline at end of file\n"
        );
        assert_eq!(diff(b"same", b"same").unwrap(), "");
        assert_eq!(diff(b"\xff", b"text"), None);
    }

    #[test]
    fn records_round_trip_and_live_under_their_utc_month() {
        let now: ZonedDateTime = "2026-11-30T23:30:00-07:00[America/Denver]".parse().unwrap();
        let mut record = TurnRecord::start(Actor::Human("local".into()), &now, None);
        record.set_change(Change::created(&VaultPath::new("a.md").unwrap(), b"text"));
        assert_eq!(record.started, "2026-11-30T23:30:00-07:00");
        assert_eq!(record.file_name(), format!("turns/2026/12/{}.changes.json", record.turn));
        assert_eq!(TurnRecord::parse(&record.to_json().unwrap()).unwrap(), record);
    }

    #[test]
    fn unknown_formats_are_rejected_and_unknown_fields_ignored() {
        let error = TurnRecord::parse(br#"{"format": 2, "anything": true}"#).unwrap_err();
        assert!(matches!(error, RecordError::UnknownFormat(2)));
        let known = br#"{"format":1,"turn":"x","actor":"external","scope":[],"state":"active",
            "started":"","completed":null,"changes":[],"later":1}"#;
        assert_eq!(TurnRecord::parse(known).unwrap().actor, Actor::External);
    }
}
