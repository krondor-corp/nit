//! `repo_issues` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::pickup::PickupRepo;
use crate::Method;

pub const NAME: &str = "repo_issues";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct RepoIssues {
    /// A registered repo's name (see repo_ls).
    pub repo: String,
}

impl Method for RepoIssues {
    const NAME: &'static str = NAME;
    /// Every open issue, in board order, with what pickup would do.
    type Output = PickupRepo;
}
