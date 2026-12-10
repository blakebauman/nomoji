//! Takes a turn as an agent, for Playwright: see `web/app/e2e/review.spec.ts`. The vault must not
//! be open elsewhere.
//!
//! Reads `{"vault", "intent", "memo", "writes": [{"create" | "edit", "content"}]}` from standard
//! input.

use std::error::Error;
use std::fs;
use std::io;
use std::path::PathBuf;

use jiff::SignedDuration;
use nomoji_turn::{
    Actor, AgentWrite, Budget, Edit, Gates, Glob, Grant, Memo, Session, TurnRequest,
};
use nomoji_vault::{ContentHash, VaultPath};
use serde::Deserialize;

#[derive(Deserialize)]
struct Script {
    vault: PathBuf,
    intent: String,
    memo: String,
    writes: Vec<Write>,
}

#[derive(Deserialize)]
struct Write {
    create: Option<String>,
    edit: Option<String>,
    content: String,
}

fn main() -> Result<(), Box<dyn Error>> {
    let script: Script = serde_json::from_reader(io::stdin().lock())?;
    let mut session = Session::open_with_trash(&script.vault, |path| fs::remove_file(path))?;
    let request = TurnRequest {
        actor: Actor::Agent("researcher".to_owned()),
        read: Vec::new(),
        write: vec![Glob::new("**")?],
        intent: script.intent,
        budget: Budget {
            files: 100,
            bytes: 1_000_000,
            time: SignedDuration::from_hours(1),
            tokens: None,
        },
        gates: Gates::NONE,
        replies_to: None,
    };
    let Grant::Granted(turn) = session.request_turn(request, false)? else {
        return Err("not granted".into());
    };
    for Write { create, edit, content } in script.writes {
        let write = match (create, edit) {
            (Some(path), _) => AgentWrite::Create { path: VaultPath::new(&path)?, content },
            (None, Some(path)) => {
                let expected = ContentHash::of(&fs::read(script.vault.join(&path))?);
                AgentWrite::Edit(Edit { path: VaultPath::new(&path)?, expected, content })
            }
            (None, None) => return Err("nothing to write".into()),
        };
        let _ = session.write_as(&turn, &write)?;
    }
    session.complete_turn(&turn, &Memo { body: script.memo, ..Memo::default() })?;
    Ok(())
}
