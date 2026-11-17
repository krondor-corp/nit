//! `doc_write` wire contract: method name and input. Its output is
//! [`DocWritten`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::DocWritten;
use crate::Method;

pub const NAME: &str = "doc_write";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DocWrite {
    /// Where to write: relative, `/`-separated, e.g. `skills/review.md`.
    pub path: String,
    /// The document's whole new content.
    pub content: String,
    /// Replace the document's tags with these. Omit to keep its tags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tags: Option<Vec<String>>,
    /// Only write if the document is at exactly this version; 0 means
    /// "only if there is no document there". Omit to write regardless.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect_version: Option<i64>,
}

impl Method for DocWrite {
    const NAME: &'static str = NAME;
    type Output = DocWritten;
}
