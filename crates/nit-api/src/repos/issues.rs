//! `repo_issues` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::pickup::PickupProject;
use crate::Method;

pub const NAME: &str = "repo_issues";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct RepoIssues {
    /// A registered repo's name (see repo_ls): its project's issues,
    /// where it has one project.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// A project's name, as the config has it: its issues, whether or not
    /// its repo is on this machine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
}

impl Method for RepoIssues {
    const NAME: &'static str = NAME;
    /// Every open issue, in board order, with what pickup would do.
    type Output = PickupProject;
}
