//! `worktree_rm` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "worktree_rm";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeRm {
    /// A registered repo's name. Give this or `path`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// A directory inside the repo's checkout, on the daemon's machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub branch: String,
    /// Remove the worktree even with uncommitted or untracked changes in
    /// it.
    #[serde(default)]
    pub force: bool,
}

impl Method for WorktreeRm {
    const NAME: &'static str = NAME;
    type Output = WorktreeRmOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeRmOutput {
    pub repo: String,
    /// The branch is kept; only its worktree and any session are gone.
    pub branch: String,
}
