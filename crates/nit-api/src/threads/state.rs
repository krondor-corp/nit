//! [`ThreadState`] — where a thread is: with nit, with the agent, with you, or done.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where a thread is: with nit, with the agent, with you, or done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ThreadState {
    /// Waiting to be delivered (or held in a review not yet sent).
    Pending,
    /// Delivered; the agent has not answered yet.
    Delivered,
    /// The agent replied: waiting on you.
    Answered,
    /// Done: the agent (saying how, and which commit) or you resolved it.
    Resolved,
    /// The agent (saying why) or you decided not to act on it.
    Ignored,
    /// Handed to you to decide: by the agent, with a note, or by nit when the agent did not answer.
    Escalated,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThreadStateParseError(String);

impl fmt::Display for ThreadStateParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not one of `pending`, `delivered`, `answered`, `resolved`, `ignored`, `escalated`", self.0)
    }
}

impl Error for ThreadStateParseError {}

impl ThreadState {
    /// The word it is on the wire and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            ThreadState::Pending => "pending",
            ThreadState::Delivered => "delivered",
            ThreadState::Answered => "answered",
            ThreadState::Resolved => "resolved",
            ThreadState::Ignored => "ignored",
            ThreadState::Escalated => "escalated",
        }
    }
}

impl fmt::Display for ThreadState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ThreadState {
    type Err = ThreadStateParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "pending" => Ok(ThreadState::Pending),
            "delivered" => Ok(ThreadState::Delivered),
            "answered" => Ok(ThreadState::Answered),
            "resolved" => Ok(ThreadState::Resolved),
            "ignored" => Ok(ThreadState::Ignored),
            "escalated" => Ok(ThreadState::Escalated),
            other => Err(ThreadStateParseError(other.to_string())),
        }
    }
}
