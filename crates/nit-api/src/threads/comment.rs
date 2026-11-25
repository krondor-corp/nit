//! `thread_comment` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{Lines, ThreadInfo};
use crate::Method;

pub const NAME: &str = "thread_comment";

/// Start a thread for a worker: on it (no `path`), on a file, or on lines of a file in a snapshot. Delivered when the agent next stops, or held in the worker's open review.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ThreadComment {
    /// The worker's repo and branch.
    pub repo: String,
    pub branch: String,
    pub body: String,
    /// The file, relative to the worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The lines, which need `path` and `snapshot`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lines: Option<Lines>,
    /// The snapshot (from `worktree_snapshot`) the lines are of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot: Option<String>,
}

impl Method for ThreadComment {
    const NAME: &'static str = NAME;
    type Output = ThreadInfo;
}
