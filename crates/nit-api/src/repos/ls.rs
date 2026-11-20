//! `repo_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::RepoInfo;
use crate::Method;

pub const NAME: &str = "repo_ls";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct RepoLs {}

impl Method for RepoLs {
    const NAME: &'static str = NAME;
    type Output = RepoLsOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RepoLsOutput {
    /// Sorted by name.
    pub repos: Vec<RepoInfo>,
}
