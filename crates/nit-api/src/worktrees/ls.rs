//! `worktree_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::WorktreeInfo;
use crate::Method;

pub const NAME: &str = "worktree_ls";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeLs {
    /// Only this repo's. Omit, with `path`, for every repo's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// Only those of the repo this directory, on the daemon's machine, is
    /// in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Only the ones that have, or had, an agent: the workers.
    #[serde(default)]
    pub agents: bool,
}

impl Method for WorktreeLs {
    const NAME: &'static str = NAME;
    type Output = WorktreeLsOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeLsOutput {
    /// Sorted by repo, then oldest first.
    pub worktrees: Vec<WorktreeInfo>,
}
