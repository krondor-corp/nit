//! [`HarnessName`] — what a harness is called in the config.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// What a harness is called: letters, digits, `-` and `_`. An agent
/// names the harness it runs in by this.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct HarnessName(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a harness name: use letters, digits, `-` and `_`")]
pub struct HarnessNameError(String);

impl HarnessName {
    /// Check `raw` and take it as it is: nothing is trimmed or adjusted.
    pub fn parse(raw: &str) -> Result<Self, HarnessNameError> {
        if Self::is_valid(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(HarnessNameError(raw.to_string()))
        }
    }

    fn is_valid(raw: &str) -> bool {
        !raw.is_empty()
            && raw
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for HarnessName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for HarnessName {
    type Err = HarnessNameError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

impl TryFrom<String> for HarnessName {
    type Error = HarnessNameError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<HarnessName> for String {
    fn from(name: HarnessName) -> Self {
        name.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_what_fits_and_refuses_the_rest_by_name() {
        for good in ["claude", "ck", "work_2"] {
            assert_eq!(HarnessName::parse(good).unwrap().as_str(), good);
        }
        for bad in ["a b", "a.b"] {
            let error = HarnessName::parse(bad).unwrap_err().to_string();
            assert!(error.contains(bad), "{bad:?}: {error}");
        }
    }
}
