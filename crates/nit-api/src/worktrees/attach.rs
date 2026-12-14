//! `worktree_attach` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::WorktreeInfo;
use crate::Method;

pub const NAME: &str = "worktree_attach";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct WorktreeAttach {
    /// A worktree of a registered repo, made outside nit, on the daemon's
    /// machine: any directory in it. Never the repo's main checkout, and
    /// on a branch nit does not already track.
    pub path: String,
}

impl Method for WorktreeAttach {
    const NAME: &'static str = NAME;
    type Output = WorktreeInfo;
}
