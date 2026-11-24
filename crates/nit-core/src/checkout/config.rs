//! [`CheckoutConfig`] — a repo's optional `nit.toml`.
//!
//! ```toml
//! [worktree]
//! base = "origin/main"        # what new branches fork from
//! copy = [".env"]             # untracked files to copy into a new worktree
//! on_create = "npm install"   # run in a new worktree, after the copy
//!
//! [agent]
//! name = "opus"               # which of the machine's agents works on this repo
//! ```

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use serde::Deserialize;

use super::worktree::CheckoutError;

pub const CONFIG_FILE: &str = "nit.toml";

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct CheckoutConfig {
    pub worktree: WorktreeConfig,
    pub agent: AgentConfig,
}

/// How a server starts an agent on this repo. Unused by `nit worktree`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AgentConfig {
    /// Which of the agents on the server's machine a worker here runs,
    /// when the spawn names none.
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct WorktreeConfig {
    /// What a new branch forks from. Unset: the remote's default branch,
    /// else `HEAD`.
    pub base: Option<String>,
    /// Paths (relative to the repo root) copied into a new worktree: the
    /// untracked files a checkout needs, like `.env`.
    pub copy: Vec<String>,
    /// A shell command run in a new worktree once it exists.
    pub on_create: Option<String>,
}

impl CheckoutConfig {
    /// `<root>/nit.toml`, or the defaults when there isn't one.
    pub fn load(root: &Path) -> Result<Self, CheckoutError> {
        let path = root.join(CONFIG_FILE);
        match fs::read_to_string(&path) {
            Ok(text) => toml::from_str(&text).map_err(|e| CheckoutError::Config {
                path,
                msg: e.to_string(),
            }),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self::default()),
            Err(source) => Err(CheckoutError::Io { path, source }),
        }
    }
}
