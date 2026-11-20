//! `worker_rm` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "worker_rm";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WorkerRm {
    pub repo: String,
    pub branch: String,
    /// Remove the worktree even with uncommitted or untracked changes in
    /// it.
    #[serde(default)]
    pub force: bool,
}

impl Method for WorkerRm {
    const NAME: &'static str = NAME;
    type Output = WorkerRmOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorkerRmOutput {
    pub repo: String,
    /// The branch is kept; only its worktree and session are gone.
    pub branch: String,
}
