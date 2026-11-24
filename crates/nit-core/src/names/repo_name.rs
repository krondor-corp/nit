//! [`RepoName`] — what a registered repo is called.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// The longest one can be.
const MAX: usize = 40;

/// What a repo is called: lowercase letters and digits, in groups joined
/// by single dashes. It names a checkout on this machine, not a remote.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RepoName(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a repo name: use lowercase letters, digits and single dashes")]
pub struct RepoNameError(String);

impl RepoName {
    /// Check `raw` and take it as it is: nothing is trimmed or adjusted.
    pub fn parse(raw: &str) -> Result<Self, RepoNameError> {
        if Self::is_valid(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(RepoNameError(raw.to_string()))
        }
    }

    fn is_valid(raw: &str) -> bool {
        raw.len() <= MAX
            && raw.split('-').all(|part| {
                !part.is_empty()
                    && part
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            })
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for RepoName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for RepoName {
    type Err = RepoNameError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

impl TryFrom<String> for RepoName {
    type Error = RepoNameError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<RepoName> for String {
    fn from(name: RepoName) -> Self {
        name.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_what_fits_and_refuses_the_rest_by_name() {
        for good in ["zim", "side-project", "app2", "a-b-c"] {
            assert_eq!(RepoName::parse(good).unwrap().as_str(), good);
        }
        for bad in ["Zim", "two words", "-x", "x-", "a--b", "a/b"] {
            let error = RepoName::parse(bad).unwrap_err().to_string();
            assert!(error.contains(bad), "{bad:?}: {error}");
        }
    }
}
