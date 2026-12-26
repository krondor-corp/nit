//! [`Author`] — who wrote a message in a thread.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Who wrote a message in a thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Author {
    /// The person nit runs for.
    You,
    /// The worker's agent, through nit's tools.
    Agent,
    /// nit itself: handing back a thread for an agent that did not
    /// answer, or what it saw on the worker's PR (a failing check).
    Nit,
    /// Someone on GitHub, reviewing the worker's PR: who is the message's
    /// `author_name`, their login.
    Github,
    /// Someone commenting on the worker's Linear issue: who is the
    /// message's `author_name`. Never `You`, whoever it is: anyone in the
    /// workspace can.
    Linear,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorParseError(String);

impl fmt::Display for AuthorParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is not one of `you`, `agent`, `nit`, `github`, `linear`",
            self.0
        )
    }
}

impl Error for AuthorParseError {}

impl Author {
    /// The word it is on the wire and in the database.
    pub const fn as_str(self) -> &'static str {
        match self {
            Author::You => "you",
            Author::Agent => "agent",
            Author::Nit => "nit",
            Author::Github => "github",
            Author::Linear => "linear",
        }
    }
}

impl fmt::Display for Author {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Author {
    type Err = AuthorParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "you" => Ok(Author::You),
            "agent" => Ok(Author::Agent),
            "nit" => Ok(Author::Nit),
            "github" => Ok(Author::Github),
            "linear" => Ok(Author::Linear),
            other => Err(AuthorParseError(other.to_string())),
        }
    }
}
