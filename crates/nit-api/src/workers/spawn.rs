//! `worker_spawn` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::WorkerInfo;
use crate::Method;

pub const NAME: &str = "worker_spawn";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct WorkerSpawn {
    /// A registered repo's name (see repo_ls).
    pub repo: String,
    /// The branch to work on. An existing branch (here or on the remote)
    /// is checked out; otherwise a new one is forked from `base`.
    pub branch: String,
    /// What a new branch forks from: any ref, including another worker's
    /// branch. Omit for the repo's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base: Option<String>,
    /// The branch of a worker in the same repo that this one reports to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    /// What to tell the agent to do: given to it as it starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prompt: Option<String>,
    /// The shell command the session runs, over the repo's `nit.toml`
    /// (`[agent] command`) and the default, `claude`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

impl Method for WorkerSpawn {
    const NAME: &'static str = NAME;
    type Output = WorkerInfo;
}
