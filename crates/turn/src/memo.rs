//! What an agent says about its turn.

use std::fmt::Write;

use serde::Serialize;

use crate::{Op, TurnRecord};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Memo {
    /// Markdown.
    pub body: String,
    pub links_added: Vec<String>,
    pub open_questions: Vec<String>,
    pub next: Option<Next>,
}

/// Who acts next, as a memo suggests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Next {
    pub suggested_actor: String,
    pub reason: String,
}

impl Memo {
    /// The memo's file, as specified in `docs/spec/turns.md`.
    pub(crate) fn to_markdown(&self, record: &TurnRecord) -> Result<String, serde_json::Error> {
        #[derive(Serialize)]
        struct ChangeLine<'a> {
            path: &'a str,
            op: Op,
        }
        let mut text = String::from("---\n");
        // JSON is YAML too, and leaves no room for a value to pass for another key.
        let mut line = |key: &str, value: serde_json::Value| {
            let _ = writeln!(text, "{key}: {value}");
        };
        line("turn", serde_json::to_value(&record.turn)?);
        line("actor", serde_json::to_value(&record.actor)?);
        line("scope", serde_json::to_value(&record.scope)?);
        line("started", serde_json::to_value(&record.started)?);
        line("completed", serde_json::to_value(&record.completed)?);
        line("status", serde_json::to_value(record.state)?);
        let changes = record.changes.iter().map(|c| ChangeLine { path: &c.path, op: c.op });
        line("changes", serde_json::to_value(changes.collect::<Vec<_>>())?);
        line("links_added", serde_json::to_value(&self.links_added)?);
        line("open_questions", serde_json::to_value(&self.open_questions)?);
        line("next", serde_json::to_value(&self.next)?);
        let _ = write!(text, "---\n\n{}\n", self.body.trim());
        Ok(text)
    }
}
