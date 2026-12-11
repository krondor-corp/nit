//! `repo_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::RepoInfo;
use crate::Method;

pub const NAME: &str = "repo_ls";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct RepoLs {}

impl Method for RepoLs {
    const NAME: &'static str = NAME;
    type Output = RepoLsOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct RepoLsOutput {
    /// The registered repos, which work can be spawned in. Sorted by
    /// name.
    pub repos: Vec<RepoInfo>,
    /// The repos the config declares that are not registered (yet), and
    /// why. Sorted by name.
    #[serde(default)]
    pub declared: Vec<DeclaredRepo>,
}

/// A repo the config declares, not registered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DeclaredRepo {
    pub name: String,
    /// The repo on its host.
    pub origin: String,
    /// Where the config says its checkout is, on the server's machine.
    pub path: String,
    #[serde(flatten)]
    pub standing: Standing,
}

/// How a declared repo that is not registered stands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "state", rename_all = "lowercase")]
pub enum Standing {
    /// The daemon has not looked at it yet.
    Waiting,
    /// Nothing was at its path: it is being cloned there.
    Cloning,
    /// Its path holds something else, or it could not be cloned: nit
    /// changes nothing there.
    Refused { why: String },
}
