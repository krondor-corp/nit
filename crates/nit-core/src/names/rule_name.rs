//! [`RuleName`] — what a pickup rule is called.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// What a pickup rule is called: letters, digits, `-` and `_`. A rule
/// under `[rules.<name>]` goes by that name; one written in place in a
/// repo's `pickup` goes by its place there, counting from 1. It is what
/// `nit issue new --rule` takes.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RuleName(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a rule name: use letters, digits, `-` and `_`")]
pub struct RuleNameError(String);

impl RuleName {
    /// Check `raw` and take it as it is: nothing is trimmed or adjusted.
    pub fn parse(raw: &str) -> Result<Self, RuleNameError> {
        if Self::is_valid(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(RuleNameError(raw.to_string()))
        }
    }

    fn is_valid(raw: &str) -> bool {
        !raw.is_empty()
            && raw
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    }

    /// The name of the rule written in place at `at` in a repo's
    /// `pickup`, counting from 1.
    pub fn numbered(at: usize) -> Self {
        Self(at.to_string())
    }

    /// Whether it is a number, as only a rule written in place is.
    pub fn is_number(&self) -> bool {
        self.0.chars().all(|c| c.is_ascii_digit())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RuleName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for RuleName {
    type Err = RuleNameError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

impl TryFrom<String> for RuleName {
    type Error = RuleNameError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<RuleName> for String {
    fn from(name: RuleName) -> Self {
        name.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_what_fits_and_refuses_the_rest_by_name() {
        for good in ["opus", "sonnet-bot", "ui_2", "2"] {
            assert_eq!(RuleName::parse(good).unwrap().as_str(), good);
        }
        for bad in ["a b", "a/b", "é"] {
            let error = RuleName::parse(bad).unwrap_err().to_string();
            assert!(error.contains(bad), "{bad:?}: {error}");
        }
    }
}
