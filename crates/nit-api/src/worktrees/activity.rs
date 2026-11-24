//! [`Activity`] — what a running worker's agent last said it was doing, through its hooks.

use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// What a running worker's agent last said it was doing, through its hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Activity {
    /// In a turn.
    Working,
    /// Finished its turn; nothing queued.
    Idle,
    /// Stopped on a question only a person can answer (a permission prompt).
    Waiting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivityParseError(String);

impl fmt::Display for ActivityParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not one of `working`, `idle`, `waiting`", self.0)
    }
}

impl std::error::Error for ActivityParseError {}

impl Activity {
    /// The word it is on the wire and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            Activity::Working => "working",
            Activity::Idle => "idle",
            Activity::Waiting => "waiting",
        }
    }
}

impl fmt::Display for Activity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Activity {
    type Err = ActivityParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "working" => Ok(Activity::Working),
            "idle" => Ok(Activity::Idle),
            "waiting" => Ok(Activity::Waiting),
            other => Err(ActivityParseError(other.to_string())),
        }
    }
}
