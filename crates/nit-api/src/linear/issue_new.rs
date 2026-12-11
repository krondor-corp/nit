//! `issue_new` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{IssuePriority, IssueState};
use crate::Method;

pub const NAME: &str = "issue_new";

/// File a Linear issue for a repo, in its team and project, unstarted.
#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct IssueNew {
    pub repo: String,
    pub title: String,
    /// Markdown.
    #[serde(default)]
    pub description: String,
    /// The repo's pickup rule it is for, counting from 1, as `repo_issues`
    /// lists them: it is filed with what that rule takes (labels,
    /// assignee, priority), so the rule's agent starts on it, and pickup
    /// looks at once; `labels` add to the rule's, and `assignee` and
    /// `priority` replace its own. Left out: an issue no rule is asked to
    /// take.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<usize>,
    /// Its state; `unstarted` if left out. It is filed in the team's
    /// first state of that type. Pickup only takes an unstarted issue,
    /// so a rule needs one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<IssueState>,
    /// Who it is assigned to: `me` is whoever the daemon's Linear key is;
    /// else a user's email, name or display name, bot users included,
    /// which must be exactly one user.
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
    /// The rule that takes it, counting from 1, if one does.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<usize>,
    /// The agent that rule gives it to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent: Option<String>,
}

impl Method for IssueNew {
    const NAME: &'static str = NAME;
    type Output = IssueNewOutput;
}
