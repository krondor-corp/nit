//! `doc_cat` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "doc_cat";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DocCat {
    /// The document's path, e.g. `skills/rust/errors.md`.
    pub path: String,
    /// An earlier version to read. Omit for the latest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<i64>,
}

impl Method for DocCat {
    const NAME: &'static str = NAME;
    type Output = DocCatOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DocCatOutput {
    pub path: String,
    pub content: String,
    pub tags: Vec<String>,
    /// The version this content is. Pass it as `expect_version` when
    /// writing back, so a change made in between is not overwritten.
    pub version: i64,
    /// RFC 3339.
    pub updated_at: String,
}
