//! [`ReviewState`] — where a review is.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Where a review is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    /// Being written: its threads are held.
    Open,
    /// Sent: its threads are delivered together.
    Sent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewStateParseError(String);

impl fmt::Display for ReviewStateParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not one of `open`, `sent`", self.0)
    }
}

impl Error for ReviewStateParseError {}

impl ReviewState {
    /// The word it is on the wire and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            ReviewState::Open => "open",
            ReviewState::Sent => "sent",
        }
    }
}

impl fmt::Display for ReviewState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ReviewState {
    type Err = ReviewStateParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "open" => Ok(ReviewState::Open),
            "sent" => Ok(ReviewState::Sent),
            other => Err(ReviewStateParseError(other.to_string())),
        }
    }
}
