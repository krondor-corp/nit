//! `worktree_diff` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "worktree_diff";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeDiff {
    pub repo: String,
    pub branch: String,
    /// A snapshot (a message's, or from worktree_snapshot). Omit for
    /// where the branch forked from its base.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<String>,
    /// A later snapshot.
    pub to: String,
}

impl Method for WorktreeDiff {
    const NAME: &'static str = NAME;
    type Output = WorktreeDiffOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeDiffOutput {
    /// What it is from: the snapshot, or the base.
    pub from: String,
    pub to: String,
    /// Unified.
    pub diff: String,
}
