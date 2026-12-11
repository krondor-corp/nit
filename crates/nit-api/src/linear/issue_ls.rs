//! `issue_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{IssueInfo, IssueState};
use crate::Method;

pub const NAME: &str = "issue_ls";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct IssueLs {
    /// The team's key: `KRO`.
    pub team: String,
    /// The Linear profile the team is in. Needed only where more than one
    /// profile has a team of that key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Only these projects, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<String>,
    /// Only issues with every one of these labels.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// Only issues in these states. Omit for all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<IssueState>,
    /// Only those assigned to the key's own user.
    #[serde(default)]
    pub mine: bool,
}

impl Method for IssueLs {
    const NAME: &'static str = NAME;
    type Output = IssueLsOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssueLsOutput {
    pub issues: Vec<IssueInfo>,
}
