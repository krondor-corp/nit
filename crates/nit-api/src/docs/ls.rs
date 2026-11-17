//! `doc_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "doc_ls";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct DocLs {
    /// Only documents at or under this path, as a folder: `skills` covers
    /// `skills/rust/errors.md`. Omit for everything.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefix: Option<String>,
    /// Only documents carrying every one of these tags.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
}

impl Method for DocLs {
    const NAME: &'static str = NAME;
    type Output = DocLsOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DocLsOutput {
    /// Sorted by path.
    pub documents: Vec<DocSummary>,
}

/// A document without its content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DocSummary {
    pub path: String,
    pub tags: Vec<String>,
    pub version: i64,
    /// The content's length in bytes.
    pub size: i64,
    /// RFC 3339.
    pub updated_at: String,
}
