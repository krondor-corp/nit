//! [`Outcome`] — how you close a thread.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How you close a thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// It is done.
    Resolved,
    /// It will not be acted on.
    Ignored,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutcomeParseError(String);

impl fmt::Display for OutcomeParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not one of `resolved`, `ignored`", self.0)
    }
}

impl Error for OutcomeParseError {}

impl Outcome {
    /// The word it is on the wire and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            Outcome::Resolved => "resolved",
            Outcome::Ignored => "ignored",
        }
    }
}

impl fmt::Display for Outcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Outcome {
    type Err = OutcomeParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "resolved" => Ok(Outcome::Resolved),
            "ignored" => Ok(Outcome::Ignored),
            other => Err(OutcomeParseError(other.to_string())),
        }
    }
}
