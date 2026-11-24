//! Linear wire contracts: the connections nit reads Linear through, and
//! the issues and documents it reads.

pub mod connect;
pub mod connections;
pub mod disconnect;
pub mod issue_get;
pub mod issue_ls;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use connect::LinearConnect;
pub use connections::{LinearLs, LinearLsOutput};
pub use disconnect::{LinearDisconnect, LinearDisconnectOutput};
pub use issue_get::IssueGet;
pub use issue_ls::{IssueLs, IssueLsOutput};

/// A Linear API key nit holds, by name. The key itself is never sent back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct ConnectionInfo {
    pub name: String,
    /// Who the key is, as Linear says. Only filled in when it was just
    /// checked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
    /// RFC 3339.
    pub created_at: String,
}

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
    /// What the team calls its state: `In Progress`.
    pub state: String,
    /// Linear's kind for that state: `triage`, `backlog`, `unstarted`,
    /// `started`, `completed` or `canceled`.
    pub state_type: String,
    /// 0 is none; 1 is urgent, 4 is low.
    pub priority: u8,
    /// The team's key: `KRO`.
    pub team: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<String>,
    /// Its parent issue, as `KRO-3 Title`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    pub labels: Vec<String>,
    pub blocked_by: Vec<BlockerInfo>,
    /// The documents attached to it or linked from its description, with
    /// their text. Filled in by issue_get, empty in a listing.
    pub documents: Vec<DocumentInfo>,
}
