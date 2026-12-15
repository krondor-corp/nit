//! `issue_new` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{IssuePriority, IssueState};
use crate::Method;

pub const NAME: &str = "issue_new";

/// File a Linear issue for a project, in its team and Linear project,
/// unstarted.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct IssueNew {
    /// The project it is for, as the config names it. Its repo need not
    /// be on this machine. A worker naming neither this nor `repo` files
    /// in its own project, and may name only one of its own profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// A registered repo, for its project, where it has one: what to
    /// give instead of `project`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    pub title: String,
    /// Markdown.
    #[serde(default)]
    pub description: String,
    /// The project's pickup rule it is for, by the name `repo_issues`
    /// lists it by: it is filed with what that rule takes (labels,
    /// assignee, priority), so the rule's agent starts on it, and pickup
    /// looks at once; `labels` add to the rule's, and `assignee` and
    /// `priority` replace its own. Left out: an issue no rule is asked to
    /// take.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// Its state; `unstarted` if left out. It is filed in the team's
    /// first state of that type. Pickup only takes an unstarted issue,
    /// so a rule needs one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<IssueState>,
    /// Who it is assigned to: `me` is whoever the key of the project's
    /// Linear profile is; else a user's email, name or display name, bot
    /// users included, which must be exactly one user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    /// Labels, by name, whatever their case: each must be one Linear has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<IssuePriority>,
    /// Which of the rule's `any` alternatives, counting from 1; the first
    /// if left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alternative: Option<usize>,
    /// The issues that block it: `KRO-12`. Each must be an issue Linear
    /// has. Pickup leaves it until they are all done.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_by: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssueNewOutput {
    /// `KRO-12`.
    pub identifier: String,
    pub url: String,
    /// The name of the rule that takes it, if one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
    /// The agent that rule gives it to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

impl Method for IssueNew {
    const NAME: &'static str = NAME;
    type Output = IssueNewOutput;
}
