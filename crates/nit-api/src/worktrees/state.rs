//! [`WorktreeState`] — where a worktree is in its life.

use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where a worktree is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorktreeState {
    /// Being set up: see `phase`.
    Starting,
    /// Made, with no agent in it.
    Ready,
    /// An agent's session is up in it.
    Running,
    /// Setup failed at `phase`; `error` says how. What was made is kept.
    Failed,
    /// Its agent's session has ended. The worktree is still there.
    Exited,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorktreeStateParseError(String);

impl fmt::Display for WorktreeStateParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is not one of `starting`, `ready`, `running`, `failed`, `exited`",
            self.0
        )
    }
}

impl std::error::Error for WorktreeStateParseError {}

impl WorktreeState {
    /// The word it is on the wire and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            WorktreeState::Starting => "starting",
            WorktreeState::Ready => "ready",
            WorktreeState::Running => "running",
            WorktreeState::Failed => "failed",
            WorktreeState::Exited => "exited",
        }
    }
}

impl fmt::Display for WorktreeState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for WorktreeState {
    type Err = WorktreeStateParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "starting" => Ok(WorktreeState::Starting),
            "ready" => Ok(WorktreeState::Ready),
            "running" => Ok(WorktreeState::Running),
            "failed" => Ok(WorktreeState::Failed),
            "exited" => Ok(WorktreeState::Exited),
            other => Err(WorktreeStateParseError(other.to_string())),
        }
    }
}
