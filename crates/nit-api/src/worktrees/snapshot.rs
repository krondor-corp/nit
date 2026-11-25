//! `worktree_snapshot` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "worktree_snapshot";

/// Snapshot a worktree as it is now, uncommitted changes included, and give its diff: from where it forked from its base, or since an earlier snapshot.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeSnapshot {
    /// A registered repo's name.
    pub repo: String,
    pub branch: String,
    /// An earlier snapshot: the diff is what changed since it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
}

impl Method for WorktreeSnapshot {
    const NAME: &'static str = NAME;
    type Output = WorktreeSnapshotOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeSnapshotOutput {
    /// The snapshot's commit: what a line comment is written against.
    pub snapshot: String,
    /// What the diff is from: the base, or the earlier snapshot.
    pub from: String,
    /// A unified diff.
    pub diff: String,
}
