//! Linear wire contracts: the issues nit reads and files, with the key
//! of the Linear profile each is in, and the documents they link to.

pub mod issue_get;
pub mod issue_ls;
pub mod issue_new;
pub mod issue_priority;
pub mod issue_set;
pub mod issue_state;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use issue_get::IssueGet;
pub use issue_ls::{IssueLs, IssueLsOutput};
pub use issue_new::{IssueNew, IssueNewOutput};
pub use issue_priority::{IssuePriority, IssuePriorityParseError};
pub use issue_set::IssueSet;
pub use issue_state::{IssueState, IssueStateParseError};

/// An issue that blocks another.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct BlockerInfo {
    pub identifier: String,
    /// Whether it is finished.
    pub done: bool,
}

/// A Linear document, with its text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DocumentInfo {
    pub title: String,
    pub url: String,
    /// Markdown.
    pub content: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct IssueInfo {
    /// `KRO-12`.
    pub identifier: String,
    pub title: String,
    /// Markdown.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub url: String,
    /// The branch name Linear suggests for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch_name: Option<String>,
    pub state: IssueState,
    /// 0 is none; 1 is urgent, 4 is low.
    pub priority: u8,
    /// The team's key: `KRO`.
    pub team: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Who it is assigned to, by name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<String>,
    /// Its parent issue, as `KRO-3 Title`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub labels: Vec<String>,
    pub blocked_by: Vec<BlockerInfo>,
    /// The documents attached to it or linked from its description, with
    /// their text. Filled in by issue_get, empty in a listing.
    pub documents: Vec<DocumentInfo>,
}
