//! `issue_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::IssueInfo;
use crate::Method;

pub const NAME: &str = "issue_ls";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct IssueLs {
    /// The team's key: `KRO`.
    pub team: String,
    /// Only these projects, by name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub projects: Vec<String>,
    /// Only issues with every one of these labels.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// Only these kinds of state: `triage`, `backlog`, `unstarted`,
    /// `started`, `completed`, `canceled`. Omit for all.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub states: Vec<String>,
    /// Only those assigned to the connection's own user.
    #[serde(default)]
    pub mine: bool,
    /// Which Linear connection. Omit when there is only one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
}

impl Method for IssueLs {
    const NAME: &'static str = NAME;
    type Output = IssueLsOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssueLsOutput {
    pub issues: Vec<IssueInfo>,
}
