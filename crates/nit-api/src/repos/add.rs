//! `repo_add` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::RepoInfo;
use crate::Method;

pub const NAME: &str = "repo_add";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct RepoAdd {
    /// What to call the repo: lowercase letters, digits and single dashes.
    pub name: String,
    /// An absolute path on the server's machine, inside a git checkout.
    pub path: String,
}

impl Method for RepoAdd {
    const NAME: &'static str = NAME;
    type Output = RepoInfo;
}
