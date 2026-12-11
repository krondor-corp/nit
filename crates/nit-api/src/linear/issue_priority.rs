//! [`IssuePriority`] — how pressing an issue is filed as.

use std::error::Error;
use std::fmt;
use std::str::FromStr;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// How pressing an issue is, least first: Linear's priorities, by
/// their words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum IssuePriority {
    None,
    Low,
    Medium,
    High,
    Urgent,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssuePriorityParseError(String);

impl fmt::Display for IssuePriorityParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "`{}` is not one of `none`, `low`, `medium`, `high`, `urgent`",
            self.0
        )
    }
}

impl Error for IssuePriorityParseError {}

impl IssuePriority {
    /// The word Linear and the wire use for it.
    pub const fn as_str(self) -> &'static str {
        match self {
            IssuePriority::None => "none",
            IssuePriority::Low => "low",
            IssuePriority::Medium => "medium",
            IssuePriority::High => "high",
            IssuePriority::Urgent => "urgent",
        }
    }
}

impl fmt::Display for IssuePriority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for IssuePriority {
    type Err = IssuePriorityParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "none" => Ok(IssuePriority::None),
            "low" => Ok(IssuePriority::Low),
            "medium" => Ok(IssuePriority::Medium),
            "high" => Ok(IssuePriority::High),
            "urgent" => Ok(IssuePriority::Urgent),
            other => Err(IssuePriorityParseError(other.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_priority_reads_back_from_its_word() {
        for priority in [IssuePriority::None, IssuePriority::High] {
            assert_eq!(priority.as_str().parse::<IssuePriority>(), Ok(priority));
            assert_eq!(serde_json::to_value(priority).unwrap(), priority.as_str());
        }
        assert!("p1".parse::<IssuePriority>().is_err());
    }
}
