//! [`ProjectName`] — a project, as the config calls it: where issues are in Linear.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::RepoName;

/// The longest one can be.
const MAX: usize = 40;

/// What a project is called: lowercase letters and digits, in groups joined
/// by single dashes, as a repo's name is: a repo's own Linear settings
/// are read as a project of its name.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProjectName(String);

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a project name: use lowercase letters, digits and single dashes")]
pub struct ProjectNameError(String);

impl ProjectName {
    /// Check `raw` and take it as it is: nothing is trimmed or adjusted.
    pub fn parse(raw: &str) -> Result<Self, ProjectNameError> {
        if Self::is_valid(raw) {
            Ok(Self(raw.to_string()))
        } else {
            Err(ProjectNameError(raw.to_string()))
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

    /// The project a repo's own Linear settings (`[repos.<name>]` with a
    /// `team`, `project` or `pickup`) are read as: one of the repo's name.
    /// A repo's name is always a project's.
    pub fn of_repo(repo: &RepoName) -> Self {
        Self(repo.as_str().to_string())
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for ProjectName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl FromStr for ProjectName {
    type Err = ProjectNameError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

impl TryFrom<String> for ProjectName {
    type Error = ProjectNameError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<ProjectName> for String {
    fn from(name: ProjectName) -> Self {
        name.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_takes_what_fits_and_refuses_the_rest_by_name() {
        for good in ["zim", "side-project", "app2", "a-b-c"] {
            assert_eq!(ProjectName::parse(good).unwrap().as_str(), good);
        }
        for bad in ["Zim", "two words", "-x", "x-", "a--b", "a/b"] {
            let error = ProjectName::parse(bad).unwrap_err().to_string();
            assert!(error.contains(bad), "{bad:?}: {error}");
        }
    }
}
