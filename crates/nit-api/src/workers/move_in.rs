//! `worker_move_in` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{PrMode, WorkerAttached};
use crate::Method;

pub const NAME: &str = "worker_move_in";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct WorkerMoveIn {
    /// A registered repo's name (see repo_ls).
    pub repo: String,
    /// The branch the new worktree is on: an existing branch (here or on
    /// the remote) is checked out, a new one is forked from `base`. One
    /// nit does not already track.
    pub branch: String,
    /// The Claude Code session to move into it, had in the repo's main
    /// checkout or anywhere else (a worktree that is gone, say). Omit to
    /// be refused with the sessions had in the main checkout, newest
    /// first, to pick from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// What a new branch forks from: any ref. Omit for the repo's
    /// default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The Linear issue it is for: `KRO-12`. Omit for the one its branch
    /// names, if it names one Linear has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    /// Which of the agents on the server's machine runs it, by name: one
    /// of Claude Code. Omit for the repo's own, else the machine's
    /// default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// How it opens its PR: `ready` (the default) or `draft`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr_mode: Option<PrMode>,
    /// Said in its task thread, after nit says where it has moved from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub say: Option<String>,
}

impl Method for WorkerMoveIn {
    const NAME: &'static str = NAME;
    type Output = WorkerAttached;
}
