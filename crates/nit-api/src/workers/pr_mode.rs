//! [`PrMode`] — how a worker opens its PR, and how long what the PR hears
//! reaches its agent.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PrMode {
    /// Opened ready for review; review comments, failing checks and
    /// conflicts reach the agent for as long as it is open.
    #[default]
    Ready,
    /// Opened as a draft; what it hears reaches the agent only while it
    /// is one. Marked ready for review, it is people's: nothing more is
    /// sent to the agent.
    Draft,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrModeParseError(String);

impl fmt::Display for PrModeParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not one of `ready`, `draft`", self.0)
    }
}

impl Error for PrModeParseError {}

impl PrMode {
    /// The word it is on the wire, in the config and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            PrMode::Ready => "ready",
            PrMode::Draft => "draft",
        }
    }

    /// Whether what a PR in this state hears goes to the agent.
    pub const fn heard(self, is_draft: bool) -> bool {
        match self {
            PrMode::Ready => true,
            PrMode::Draft => is_draft,
        }
    }
}

impl fmt::Display for PrMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for PrMode {
    type Err = PrModeParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "ready" => Ok(PrMode::Ready),
            "draft" => Ok(PrMode::Draft),
            other => Err(PrModeParseError(other.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_worker_hears_its_pr_only_while_it_is_a_draft() {
        assert!(PrMode::Draft.heard(true));
        assert!(!PrMode::Draft.heard(false));
        assert!(PrMode::Ready.heard(false) && PrMode::Ready.heard(true));
        assert_eq!("draft".parse(), Ok(PrMode::Draft));
    }
}
