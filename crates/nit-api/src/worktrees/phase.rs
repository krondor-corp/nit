//! [`Phase`] — a step of setting a worktree up.

use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// A step of setting a worktree up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    /// Making the worktree: the checkout, copied files, `on_create`.
    Worktree,
    /// Starting the multiplexer session and the agent in it.
    Session,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseParseError(String);

impl fmt::Display for PhaseParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not one of `worktree`, `session`", self.0)
    }
}

impl std::error::Error for PhaseParseError {}

impl Phase {
    /// The word it is on the wire and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            Phase::Worktree => "worktree",
            Phase::Session => "session",
        }
    }
}

impl fmt::Display for Phase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Phase {
    type Err = PhaseParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "worktree" => Ok(Phase::Worktree),
            "session" => Ok(Phase::Session),
            other => Err(PhaseParseError(other.to_string())),
        }
    }
}
