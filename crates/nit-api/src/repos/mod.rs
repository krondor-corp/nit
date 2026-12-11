//! Repo wire contracts: the checkouts on the server's machine that work
//! is spawned in, by name.

pub mod add;
pub mod issues;
pub mod ls;
pub mod prune;
pub mod rm;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use add::RepoAdd;
pub use issues::RepoIssues;
pub use ls::{DeclaredRepo, RepoLs, RepoLsOutput, Standing};
pub use prune::{RepoPrune, RepoPruneOutput};
pub use rm::{RepoRm, RepoRmOutput};

/// A repo registered in the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RepoInfo {
    /// What spawns and listings call it.
    pub name: String,
    /// Its main checkout, on the server's machine.
    pub path: String,
    /// RFC 3339.
    pub created_at: String,
    /// The repo on its host, when the config declares it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// What is wrong between it and the config, if anything: it is
    /// declared at another path, or it is out of the config but kept
    /// while nit tracks worktrees in it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trouble: Option<String>,
}
