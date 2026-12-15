//! `worker_attach` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::PrMode;
use crate::worktrees::WorktreeInfo;
use crate::Method;

pub const NAME: &str = "worker_attach";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct WorkerAttach {
    /// A worktree of a registered repo, made outside nit, on the daemon's
    /// machine: any directory in it. Never the repo's main checkout, and
    /// on a branch nit does not already track.
    pub path: String,
    /// The agent's session to resume there: a Claude Code session id, or
    /// an Antigravity conversation's. Give this or `new`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
    /// Start a new session there instead of resuming one.
    #[serde(default)]
    pub new: bool,
    /// The Linear issue it is for: `KRO-12`. Omit for the one its branch
    /// names, if it names one Linear has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    /// Which of the agents on the server's machine runs it, by name. Omit
    /// for the repo's own, else the machine's default. A session is
    /// resumed only by an agent of the harness that made it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
    /// How it opens its PR: `ready` (the default) or `draft`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr_mode: Option<PrMode>,
    /// The first message of its task thread. Omit for nit's: that it is
    /// a nit worker now, and should carry on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub say: Option<String>,
}

impl Method for WorkerAttach {
    const NAME: &'static str = NAME;
    type Output = WorktreeInfo;
}
