use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Who made a change. Written as `human:<id>`, `agent:<id>` or `external`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Actor {
    Human(String),
    Agent(String),
    /// Another program writing to the vault's files.
    External,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("not an actor: {0}")]
pub struct ParseActorError(String);

impl fmt::Display for Actor {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Human(id) => write!(f, "human:{id}"),
            Self::Agent(id) => write!(f, "agent:{id}"),
            Self::External => f.write_str("external"),
        }
    }
}

impl FromStr for Actor {
    type Err = ParseActorError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw.split_once(':') {
            Some(("human", id)) if !id.is_empty() => Ok(Self::Human(id.to_owned())),
            Some(("agent", id)) if !id.is_empty() => Ok(Self::Agent(id.to_owned())),
            None if raw == "external" => Ok(Self::External),
            _ => Err(ParseActorError(raw.to_owned())),
        }
    }
}

impl TryFrom<String> for Actor {
    type Error = ParseActorError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        raw.parse()
    }
}

impl From<Actor> for String {
    fn from(actor: Actor) -> Self {
        actor.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip() {
        for raw in ["human:local", "agent:a:b", "external"] {
            assert_eq!(raw.parse::<Actor>().unwrap().to_string(), raw);
        }
        for raw in ["", "human", "agent:", "external:x", "robot:x"] {
            assert!(raw.parse::<Actor>().is_err(), "{raw}");
        }
    }
}
