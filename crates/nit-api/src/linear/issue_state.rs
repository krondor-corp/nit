//! [`IssueState`] — where an issue is. Linear lets each team name its
//! own states (`Todo`, `In Review`), but every one is of one of these
//! fixed types, and that type is all nit knows of an issue's state.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where an issue is, in the order work moves through: Linear's state
/// `type`, under its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IssueState {
    Triage,
    Backlog,
    /// Ready to be started: `Todo`. What pickup takes.
    Unstarted,
    /// Being worked on: `In Progress`, `In Review`.
    Started,
    Completed,
    Canceled,
    /// Marked a duplicate of another issue; done with, like canceled.
    Duplicate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueStateParseError(String);

impl fmt::Display for IssueStateParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is not one of `triage`, `backlog`, `unstarted`, `started`, `completed`, `canceled`, `duplicate`",
            self.0
        )
    }
}

impl Error for IssueStateParseError {}

impl IssueState {
    /// Every state an issue is open in: what a repo's board shows.
    pub const OPEN: [IssueState; 4] = [
        IssueState::Triage,
        IssueState::Backlog,
        IssueState::Unstarted,
        IssueState::Started,
    ];

    /// The word Linear and the wire use for it.
    pub const fn as_str(self) -> &'static str {
        match self {
            IssueState::Triage => "triage",
            IssueState::Backlog => "backlog",
            IssueState::Unstarted => "unstarted",
            IssueState::Started => "started",
            IssueState::Completed => "completed",
            IssueState::Canceled => "canceled",
            IssueState::Duplicate => "duplicate",
        }
    }

    /// Nobody has started on it: starting a worker on it moves it to
    /// started.
    pub const fn is_before_started(self) -> bool {
        matches!(
            self,
            IssueState::Triage | IssueState::Backlog | IssueState::Unstarted
        )
    }

    /// Done with, one way or the other: it blocks nothing.
    pub const fn is_done(self) -> bool {
        matches!(
            self,
            IssueState::Completed | IssueState::Canceled | IssueState::Duplicate
        )
    }
}

impl fmt::Display for IssueState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for IssueState {
    type Err = IssueStateParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "triage" => Ok(IssueState::Triage),
            "backlog" => Ok(IssueState::Backlog),
            "unstarted" => Ok(IssueState::Unstarted),
            "started" => Ok(IssueState::Started),
            "completed" => Ok(IssueState::Completed),
            "canceled" => Ok(IssueState::Canceled),
            "duplicate" => Ok(IssueState::Duplicate),
            other => Err(IssueStateParseError(other.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_state_reads_back_from_its_word() {
        for state in [
            IssueState::Triage,
            IssueState::Started,
            IssueState::Canceled,
            IssueState::Duplicate,
        ] {
            assert_eq!(state.as_str().parse::<IssueState>(), Ok(state));
            assert_eq!(serde_json::to_value(state).unwrap(), state.as_str());
        }
        assert!("todo".parse::<IssueState>().is_err());
    }

    #[test]
    fn only_what_nobody_has_started_is_before_started() {
        assert!(IssueState::Backlog.is_before_started());
        assert!(!IssueState::Started.is_before_started());
        assert!(!IssueState::Completed.is_before_started());
        assert!(IssueState::Canceled.is_done());
        assert!(IssueState::Duplicate.is_done());
    }
}
