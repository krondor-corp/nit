//! `issue_get` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::IssueInfo;
use crate::Method;

pub const NAME: &str = "issue_get";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct IssueGet {
    /// The issue: `KRO-12`, or a branch name with one in it.
    pub issue: String,
    /// Which Linear connection to ask. Omit to ask each until one has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connection: Option<String>,
}

impl Method for IssueGet {
    const NAME: &'static str = NAME;
    type Output = IssueInfo;
}
