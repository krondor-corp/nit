//! [`Branch`] — a git branch's name, as nit will take one.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A branch name nit will work with: not empty, no whitespace, and not
/// starting with a dash (it would read as an option to git). Whether git
/// itself accepts it is asked of git when a worktree is made.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Branch(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a branch name")]
pub struct BranchError(String);

impl Branch {
    /// Check `raw` and take it as it is: nothing is trimmed or adjusted.
    pub fn parse(raw: &str) -> Result<Self, BranchError> {
        if Self::is_valid(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(BranchError(raw.to_string()))
        }
    }

    fn is_valid(raw: &str) -> bool {
        !raw.is_empty() && !raw.starts_with('-') && !raw.contains(char::is_whitespace)
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Branch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for Branch {
    type Err = BranchError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

impl TryFrom<String> for Branch {
    type Error = BranchError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<Branch> for String {
    fn from(name: Branch) -> Self {
        name.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_what_fits_and_refuses_the_rest_by_name() {
        for good in ["main", "fix/login", "feature/kro-12-sync", "a.b"] {
            assert_eq!(Branch::parse(good).unwrap().as_str(), good);
        }
        for bad in ["-x", "two words", "tab\there"] {
            let error = Branch::parse(bad).unwrap_err().to_string();
            assert!(error.contains(bad), "{bad:?}: {error}");
        }
    }
}
