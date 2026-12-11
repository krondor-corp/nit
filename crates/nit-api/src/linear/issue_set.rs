//! `issue_set` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{IssueInfo, IssuePriority, IssueState};
use crate::Method;

pub const NAME: &str = "issue_set";

/// Change a Linear issue: only what is named changes.
#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct IssueSet {
    /// The issue: `KRO-12`, or a branch name with one in it.
    pub issue: String,
    /// The Linear profile it is in. Needed only where more than one
    /// profile has a team of its key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// Its state: it moves to the team's first state of that type.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<IssueState>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Markdown. It replaces the whole of what it said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Who it is assigned to: `me` is whoever the key of its Linear profile
    /// is; `none` is nobody; else a user's email, name or display name,
    /// bot users included, which must be exactly one user.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    /// Labels to add, by name, whatever their case: each must be one
    /// Linear has. Its other labels stay.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub add_labels: Vec<String>,
    /// Labels to take off, by name, whatever their case: each must be
    /// one Linear has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remove_labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<IssuePriority>,
    /// Issues to add as blocking it: `KRO-12`. Each must be an issue
    /// Linear has, and not this one. What else blocks it stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocked_by: Vec<String>,
    /// Issues to take off as blocking it: each must be one that does.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unblocked_by: Vec<String>,
}

impl IssueSet {
    /// Whether it names nothing to change.
    pub fn is_empty(&self) -> bool {
        self.state.is_none()
            && self.title.is_none()
            && self.description.is_none()
            && self.assignee.is_none()
            && self.add_labels.is_empty()
            && self.remove_labels.is_empty()
            && self.priority.is_none()
            && self.blocked_by.is_empty()
            && self.unblocked_by.is_empty()
    }
}

impl Method for IssueSet {
    const NAME: &'static str = NAME;
    /// The issue as it now stands.
    type Output = IssueInfo;
}
