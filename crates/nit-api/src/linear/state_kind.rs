//! [`StateKind`] — Linear's kind of workflow state. A team names its
//! states as it likes (`Todo`, `Doing`); every one is of one of these
//! kinds, and nit goes by the kind.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Linear's kind of workflow state, in the order work moves through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StateKind {
    Triage,
    Backlog,
    /// Ready to be started: `Todo`. What pickup takes.
    Unstarted,
    /// Being worked on: `In Progress`, `In Review`.
    Started,
    Completed,
    Canceled,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateKindParseError(String);

impl fmt::Display for StateKindParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is not one of `triage`, `backlog`, `unstarted`, `started`, `completed`, `canceled`",
            self.0
        )
    }
}

impl Error for StateKindParseError {}

impl StateKind {
    /// Every kind an issue is open in: what a repo's board shows.
    pub const OPEN: [StateKind; 4] = [
        StateKind::Triage,
        StateKind::Backlog,
        StateKind::Unstarted,
        StateKind::Started,
    ];

    /// The word Linear and the wire use for it.
    pub const fn as_str(self) -> &'static str {
        match self {
            StateKind::Triage => "triage",
            StateKind::Backlog => "backlog",
            StateKind::Unstarted => "unstarted",
            StateKind::Started => "started",
            StateKind::Completed => "completed",
            StateKind::Canceled => "canceled",
        }
    }

    /// Nobody has started on it: starting a worker on it moves it to
    /// started.
    pub const fn is_before_started(self) -> bool {
        matches!(
            self,
            StateKind::Triage | StateKind::Backlog | StateKind::Unstarted
        )
    }

    /// Done with, one way or the other: it blocks nothing.
    pub const fn is_done(self) -> bool {
        matches!(self, StateKind::Completed | StateKind::Canceled)
    }
}

impl fmt::Display for StateKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for StateKind {
    type Err = StateKindParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "triage" => Ok(StateKind::Triage),
            "backlog" => Ok(StateKind::Backlog),
            "unstarted" => Ok(StateKind::Unstarted),
            "started" => Ok(StateKind::Started),
            "completed" => Ok(StateKind::Completed),
            "canceled" => Ok(StateKind::Canceled),
            other => Err(StateKindParseError(other.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_reads_back_from_its_word() {
        for kind in [StateKind::Triage, StateKind::Started, StateKind::Canceled] {
            assert_eq!(kind.as_str().parse::<StateKind>(), Ok(kind));
            assert_eq!(serde_json::to_value(kind).unwrap(), kind.as_str());
        }
        assert!("todo".parse::<StateKind>().is_err());
    }

    #[test]
    fn only_what_nobody_has_started_is_before_started() {
        assert!(StateKind::Backlog.is_before_started());
        assert!(!StateKind::Started.is_before_started());
        assert!(!StateKind::Completed.is_before_started());
        assert!(StateKind::Canceled.is_done());
    }
}
