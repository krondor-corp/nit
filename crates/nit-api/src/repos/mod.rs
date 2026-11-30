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
pub use ls::{RepoLs, RepoLsOutput};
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
}
