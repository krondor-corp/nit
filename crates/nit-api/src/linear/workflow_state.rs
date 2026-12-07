//! [`WorkflowState`] — a state an issue can be in, as Linear has it: a
//! team names its states as it likes (`Todo`, `Doing`), and each is of
//! one of Linear's fixed [`StateType`]s, which is what nit goes by.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// One of a team's workflow states: Linear's `WorkflowState`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkflowState {
    pub id: String,
    /// What the team calls it: `In Progress`.
    pub name: String,
    pub r#type: StateType,
}

/// A workflow state's `type`: Linear's own, fixed for every team, in the
/// order work moves through them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum StateType {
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
pub struct StateTypeParseError(String);

impl fmt::Display for StateTypeParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is not one of `triage`, `backlog`, `unstarted`, `started`, `completed`, `canceled`",
            self.0
        )
    }
}

impl Error for StateTypeParseError {}

impl StateType {
    /// Every type an issue is open in: what a repo's board shows.
    pub const OPEN: [StateType; 4] = [
        StateType::Triage,
        StateType::Backlog,
        StateType::Unstarted,
        StateType::Started,
    ];

    /// The word Linear and the wire use for it.
    pub const fn as_str(self) -> &'static str {
        match self {
            StateType::Triage => "triage",
            StateType::Backlog => "backlog",
            StateType::Unstarted => "unstarted",
            StateType::Started => "started",
            StateType::Completed => "completed",
            StateType::Canceled => "canceled",
        }
    }

    /// Nobody has started on it: starting a worker on it moves it to
    /// started.
    pub const fn is_before_started(self) -> bool {
        matches!(
            self,
            StateType::Triage | StateType::Backlog | StateType::Unstarted
        )
    }

    /// Done with, one way or the other: it blocks nothing.
    pub const fn is_done(self) -> bool {
        matches!(self, StateType::Completed | StateType::Canceled)
    }
}

impl fmt::Display for StateType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for StateType {
    type Err = StateTypeParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "triage" => Ok(StateType::Triage),
            "backlog" => Ok(StateType::Backlog),
            "unstarted" => Ok(StateType::Unstarted),
            "started" => Ok(StateType::Started),
            "completed" => Ok(StateType::Completed),
            "canceled" => Ok(StateType::Canceled),
            other => Err(StateTypeParseError(other.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_type_reads_back_from_its_word() {
        for r#type in [StateType::Triage, StateType::Started, StateType::Canceled] {
            assert_eq!(r#type.as_str().parse::<StateType>(), Ok(r#type));
            assert_eq!(serde_json::to_value(r#type).unwrap(), r#type.as_str());
        }
        assert!("todo".parse::<StateType>().is_err());
    }

    #[test]
    fn only_what_nobody_has_started_is_before_started() {
        assert!(StateType::Backlog.is_before_started());
        assert!(!StateType::Started.is_before_started());
        assert!(!StateType::Completed.is_before_started());
        assert!(StateType::Canceled.is_done());
    }
}
