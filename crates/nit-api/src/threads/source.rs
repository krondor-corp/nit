//! [`Source`] — where a thread was started.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    /// In nit: by you, or opened at spawn.
    #[default]
    Nit,
    /// A review thread on the worker's PR: the agent's answers to it are
    /// mirrored there.
    Github,
    /// The chat with a profile's Telegram bot: what its person writes
    /// there is said to the profile's standing worker, and its answers
    /// are sent back.
    Telegram,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceParseError(String);

impl fmt::Display for SourceParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "`{}` is not one of `nit`, `github`, `telegram`", self.0)
    }
}

impl Error for SourceParseError {}

impl Source {
    pub const fn as_str(self) -> &'static str {
        match self {
            Source::Nit => "nit",
            Source::Github => "github",
            Source::Telegram => "telegram",
        }
    }
}

impl fmt::Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Source {
    type Err = SourceParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "nit" => Ok(Source::Nit),
            "github" => Ok(Source::Github),
            "telegram" => Ok(Source::Telegram),
            other => Err(SourceParseError(other.to_string())),
        }
    }
}
