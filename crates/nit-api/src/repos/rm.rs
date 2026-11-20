//! `repo_rm` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "repo_rm";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RepoRm {
    pub name: String,
}

impl Method for RepoRm {
    const NAME: &'static str = NAME;
    type Output = RepoRmOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RepoRmOutput {
    pub name: String,
}
