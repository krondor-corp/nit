//! `doc_history` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "doc_history";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DocHistory {
    /// The document's path. A deleted document's history is still here.
    pub path: String,
}

impl Method for DocHistory {
    const NAME: &'static str = NAME;
    type Output = DocHistoryOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DocHistoryOutput {
    pub path: String,
    /// Newest first.
    pub versions: Vec<DocVersion>,
}

/// One change to a document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DocVersion {
    pub version: i64,
    /// Who made it, by email, if the account still exists.
    pub author: Option<String>,
    /// What it came through: an API key's name, or `session`.
    pub via: String,
    /// This change deleted the document.
    pub deleted: bool,
    /// The content's length in bytes after the change.
    pub size: i64,
    /// RFC 3339.
    pub created_at: String,
}
