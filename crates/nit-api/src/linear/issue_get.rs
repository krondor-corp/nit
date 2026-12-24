//! `issue_get` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::IssueInfo;
use crate::Method;

pub const NAME: &str = "issue_get";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct IssueGet {
    /// The issue: `KRO-12`, or a branch name with one in it. Leave out,
    /// with `path`, for the issue the branch checked out there is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub issue: Option<String>,
    /// A directory in a checkout on the daemon's machine. The issue is
    /// the one nit recorded for that worktree, else the one its branch's
    /// name contains. A profile's home is no one issue's: there it is the
    /// calling worker's own, and refused for anyone else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The Linear profile the issue is in. Needed only where more than
    /// one profile has a team of its key, and no worktree nit made says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
}

impl Method for IssueGet {
    const NAME: &'static str = NAME;
    type Output = IssueInfo;
}
