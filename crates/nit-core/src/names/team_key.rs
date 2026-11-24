//! [`TeamKey`] — a Linear team's key.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// A Linear team's key, as it starts its issues' ids: `KRO` in `KRO-12`.
/// Letters only, upper case.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct TeamKey(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "`{0}` is not a Linear team key: it is the letters before the dash in an issue id, as `KRO`"
)]
pub struct TeamKeyError(String);

impl TeamKey {
    /// Check `raw` and take it as it is: nothing is trimmed or adjusted.
    pub fn parse(raw: &str) -> Result<Self, TeamKeyError> {
        if Self::is_valid(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(TeamKeyError(raw.to_string()))
        }
    }

    fn is_valid(raw: &str) -> bool {
        !raw.is_empty() && raw.chars().all(|c| c.is_ascii_uppercase())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for TeamKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for TeamKey {
    type Err = TeamKeyError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

impl TryFrom<String> for TeamKey {
    type Error = TeamKeyError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<TeamKey> for String {
    fn from(name: TeamKey) -> Self {
        name.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_what_fits_and_refuses_the_rest_by_name() {
        for good in ["KRO", "A"] {
            assert_eq!(TeamKey::parse(good).unwrap().as_str(), good);
        }
        for bad in ["kro", "KRO-1", "K R"] {
            let error = TeamKey::parse(bad).unwrap_err().to_string();
            assert!(error.contains(bad), "{bad:?}: {error}");
        }
    }
}
