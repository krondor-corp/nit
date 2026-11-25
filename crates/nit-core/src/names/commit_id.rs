//! [`CommitId`] — a git commit, by its full id.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A git commit's full id: 40 hex digits (SHA-1), or 64 (SHA-256), in
/// lower case, as git prints it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct CommitId(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a commit id: it is the full id git prints, 40 or 64 hex digits")]
pub struct CommitIdError(String);

impl CommitId {
    /// Check `raw` and take it as it is: nothing is trimmed or adjusted.
    pub fn parse(raw: &str) -> Result<Self, CommitIdError> {
        if Self::is_valid(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(CommitIdError(raw.to_string()))
        }
    }

    fn is_valid(raw: &str) -> bool {
        matches!(raw.len(), 40 | 64)
            && raw
                .chars()
                .all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CommitId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for CommitId {
    type Err = CommitIdError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

impl TryFrom<String> for CommitId {
    type Error = CommitIdError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<CommitId> for String {
    fn from(id: CommitId) -> Self {
        id.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_a_full_id_and_refuses_the_rest_by_name() {
        let sha1 = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(CommitId::parse(sha1).unwrap().as_str(), sha1);
        let sha256 = "a".repeat(64);
        assert!(CommitId::parse(&sha256).is_ok());
        for bad in ["abc123", "HEAD", &sha1.to_uppercase(), &"g".repeat(40)] {
            let error = CommitId::parse(bad).unwrap_err().to_string();
            assert!(error.contains(bad), "{bad:?}: {error}");
        }
    }
}
