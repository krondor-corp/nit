//! [`AgentRun`] — what a worker's agent was started with: the agent, its
//! harness, and the line that started it, as they were then.
//!
//! A worker is its worktree, this, and its session in the harness. The
//! config is a recipe for starting workers: change it and the workers
//! already started are resumed as they were, since a session exists only
//! in the program and config directory that made it.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use nit_core::config::{Harness, Provider};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRun {
    /// The agent's name in the config, then.
    pub agent: String,
    /// Its harness's name in the config, then.
    pub harness: String,
    pub provider: Provider,
    /// Its harness's program, and config directory (`None` for the
    /// user's own).
    pub bin: String,
    pub config_dir: Option<PathBuf>,
    /// The `sh` words that started it, without its session or prompt: its
    /// variables (the harness's config directory among them), the
    /// program, the model and arguments.
    pub line: String,
}

impl AgentRun {
    /// The harness it runs in, as it was.
    pub fn harness(&self) -> Harness {
        Harness::new(self.provider, self.bin.clone(), self.config_dir.clone())
    }
}
