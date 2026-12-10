use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TurnState {
    Requested,
    Granted,
    Active,
    Completed,
    Abandoned,
    Reverted,
}

#[derive(Debug, Error, PartialEq, Eq)]
#[error("a turn cannot go from {from:?} to {to:?}")]
pub struct InvalidTransition {
    pub from: TurnState,
    pub to: TurnState,
}

impl TurnState {
    pub fn transition(self, to: Self) -> Result<Self, InvalidTransition> {
        use TurnState::{Abandoned, Active, Completed, Granted, Requested, Reverted};
        match (self, to) {
            (Requested, Granted)
            | (Granted, Active)
            | (Active, Completed | Abandoned)
            | (Completed | Abandoned, Reverted) => Ok(to),
            (from, to) => Err(InvalidTransition { from, to }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_documented_transitions_are_allowed() {
        use TurnState::*;
        let states = [Requested, Granted, Active, Completed, Abandoned, Reverted];
        let allowed = [
            (Requested, Granted),
            (Granted, Active),
            (Active, Completed),
            (Active, Abandoned),
            (Completed, Reverted),
            (Abandoned, Reverted),
        ];
        for from in states {
            for to in states {
                let ok = from.transition(to).is_ok();
                assert_eq!(ok, allowed.contains(&(from, to)), "{from:?} -> {to:?}");
            }
        }
    }
}
