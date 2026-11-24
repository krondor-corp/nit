//! [`IssueId`] — a Linear issue's id, as people write it: `KRO-12`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::team_key::TeamKey;

/// A Linear issue's id: its team's key, a dash, its number. Always upper
/// case, however it was typed.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct IssueId {
    team: TeamKey,
    number: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a Linear issue id: it looks like `KRO-12`")]
pub struct IssueIdError(String);

impl IssueId {
    /// The id `raw` is, in either case: `KRO-12` or `kro-12`.
    pub fn parse(raw: &str) -> Result<Self, IssueIdError> {
        Self::leading(raw)
            .filter(|(_, rest)| rest.is_empty())
            .map(|(id, _)| id)
            .ok_or_else(|| IssueIdError(raw.to_string()))
    }

    /// The id a branch's name carries, if it carries one: the last part
    /// of the name that starts with one. Linear names branches
    /// `feature/kro-12-sync-loses-edits`; people write `al/kro-12`.
    pub fn in_branch(branch: &str) -> Option<Self> {
        branch.rsplit('/').find_map(|part| {
            Self::leading(part)
                .filter(|(_, rest)| rest.is_empty() || rest.starts_with('-'))
                .map(|(id, _)| id)
        })
    }

    /// The id `text` starts with, and what follows it.
    fn leading(text: &str) -> Option<(Self, &str)> {
        let letters = text.chars().take_while(char::is_ascii_alphabetic).count();
        let rest = text[letters..].strip_prefix('-')?;
        let digits = rest.chars().take_while(char::is_ascii_digit).count();
        let team = TeamKey::parse(&text[..letters].to_ascii_uppercase()).ok()?;
        let number = rest[..digits].parse().ok()?;
        Some((Self { team, number }, &rest[digits..]))
    }

    pub fn team(&self) -> &TeamKey {
        &self.team
    }

    pub fn number(&self) -> u64 {
        self.number
    }
}

impl fmt::Display for IssueId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}-{}", self.team, self.number)
    }
}

impl FromStr for IssueId {
    type Err = IssueIdError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

impl TryFrom<String> for IssueId {
    type Error = IssueIdError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<IssueId> for String {
    fn from(id: IssueId) -> Self {
        id.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_is_a_team_key_and_a_number_in_either_case() {
        let id = IssueId::parse("kro-12").unwrap();
        assert_eq!(id.to_string(), "KRO-12");
        assert_eq!((id.team().as_str(), id.number()), ("KRO", 12));
        for bad in ["KRO", "KRO-", "-12", "KRO-12-fix", "K2-1", "KRO 12"] {
            assert!(IssueId::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_branch_carries_the_id_its_last_matching_part_starts_with() {
        for (branch, id) in [
            ("feature/kro-12-sync-loses-edits", Some("KRO-12")),
            ("al/KRO-7", Some("KRO-7")),
            ("kro-3", Some("KRO-3")),
            ("al/kro-13-rename-dialog", Some("KRO-13")),
            ("tidy-up", None),
            ("fix/login", None),
            // It has the shape of one. Only Linear can say it isn't.
            ("release-2", Some("RELEASE-2")),
            ("v-12x", None),
        ] {
            let found = IssueId::in_branch(branch).map(|id| id.to_string());
            assert_eq!(found.as_deref(), id, "{branch}");
        }
    }
}
