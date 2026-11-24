//! `worktree_create` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::WorktreeInfo;
use crate::Method;

pub const NAME: &str = "worktree_create";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeCreate {
    /// A registered repo's name (see repo_ls). Give this or `path`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// A directory inside the repo's checkout, on the daemon's machine. A
    /// checkout that isn't registered yet is, under its directory's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The branch. An existing one (here or on the remote) is checked
    /// out; otherwise a new one is forked from `base`.
    pub branch: String,
    /// What a new branch forks from: any ref. Omit for the repo's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
}

impl Method for WorktreeCreate {
    const NAME: &'static str = NAME;
    type Output = WorktreeInfo;
}
