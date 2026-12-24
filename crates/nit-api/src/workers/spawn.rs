//! `worker_spawn` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::PrMode;
use crate::worktrees::WorktreeInfo;
use crate::Method;

pub const NAME: &str = "worker_spawn";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct WorkerSpawn {
    /// A registered repo's name (see repo_ls), or a profile's home's: the
    /// agent then works in that directory, with no worktree, branch or
    /// PR.
    pub repo: String,
    /// The branch to work on. A worktree nit already tracks for it, with
    /// no agent running, is used. Otherwise one is made: an existing
    /// branch (here or on the remote) is checked out, a new one is
    /// forked from `base`. May be left out when `issue` is given: the
    /// branch is then the one Linear names for the issue. In a home, the
    /// worker's name there, which is any but the standing worker's: the
    /// issue's id (`kro-12`), if left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// A Linear issue to work on: `KRO-12`. The agent is given the issue
    /// and the documents it links to, before `prompt`. An issue is
    /// worked in one worktree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    /// What a new branch forks from: any ref, including another worker's
    /// branch. Omit for the repo's default, and in a home.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The branch of a worker in the same repo that this one reports to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// What to tell the agent to do: given to it as it starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// How it opens its PR: `ready` or `draft` (heard only while a
    /// draft). Omit for what the worker has: `ready`, for a new one. In a
    /// home there is no PR, and it changes nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pr_mode: Option<PrMode>,
    /// Which of the agents on the server's machine to start, by name.
    /// Omit for the repo's own (its section of the config), else its
    /// profile's, else the machine's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

impl Method for WorkerSpawn {
    const NAME: &'static str = NAME;
    type Output = WorktreeInfo;
}
