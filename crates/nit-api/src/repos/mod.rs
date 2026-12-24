//! Repo wire contracts: the checkouts on the server's machine that work
//! is spawned in, by name.

pub mod issues;
pub mod ls;
pub mod prune;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use issues::RepoIssues;
pub use ls::{DeclaredRepo, RepoLs, RepoLsOutput, Standing};
pub use prune::{RepoPrune, RepoPruneOutput};

/// A repo registered in the workspace, or a profile's home.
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
    /// The profile whose home it is, where its standing worker sits: a
    /// place nit knows beside the repos, and no checkout. A worker
    /// spawned in it works in the directory itself, on no branch. Left
    /// out for a repo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home_of: Option<String>,
}
