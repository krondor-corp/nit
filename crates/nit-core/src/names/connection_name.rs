//! [`ConnectionName`] — what a Linear connection is called.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// The longest one can be.
const MAX: usize = 40;

/// What a Linear connection is called: lowercase letters and digits, in
/// groups joined by single dashes. A workspace's name, usually.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ConnectionName(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a connection name: use lowercase letters, digits and single dashes")]
pub struct ConnectionNameError(String);

impl ConnectionName {
    /// Check `raw` and take it as it is: nothing is trimmed or adjusted.
    pub fn parse(raw: &str) -> Result<Self, ConnectionNameError> {
        if Self::is_valid(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(ConnectionNameError(raw.to_string()))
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

impl fmt::Display for ConnectionName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ConnectionName {
    type Err = ConnectionNameError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

impl TryFrom<String> for ConnectionName {
    type Error = ConnectionNameError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<ConnectionName> for String {
    fn from(name: ConnectionName) -> Self {
        name.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_what_fits_and_refuses_the_rest_by_name() {
        for good in ["krondor", "work-2"] {
            assert_eq!(ConnectionName::parse(good).unwrap().as_str(), good);
        }
        for bad in ["Krondor", "my key", "-x"] {
            let error = ConnectionName::parse(bad).unwrap_err().to_string();
            assert!(error.contains(bad), "{bad:?}: {error}");
        }
    }
}
