//! The MCP server, agent tools, provider clients and agent loop.

use nomoji_turn::InvalidTransition;
use thiserror::Error;

/// An error returned to an agent by a tool call.
#[derive(Debug, Error)]
pub enum ToolError {
    #[error(transparent)]
    InvalidTransition(#[from] InvalidTransition),
}

#[cfg(test)]
mod tests {
    use super::*;
    use nomoji_turn::TurnState;

    #[test]
    fn turn_errors_reach_agents_with_their_reason() {
        let error = TurnState::Requested.transition(TurnState::Completed).unwrap_err();
        assert_eq!(
            ToolError::from(error).to_string(),
            "a turn cannot go from Requested to Completed"
        );
    }
}
