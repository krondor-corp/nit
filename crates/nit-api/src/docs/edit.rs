//! `doc_edit` wire contract: method name and input. Its output is
//! [`DocWritten`].

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::DocWritten;
use crate::Method;

pub const NAME: &str = "doc_edit";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DocEdit {
    pub path: String,
    /// The exact text to replace. It must appear exactly once in the
    /// document: include enough around it to be unique.
    pub old: String,
    /// What to put in its place.
    pub new: String,
    /// Only edit if the document is at exactly this version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect_version: Option<i64>,
}

impl Method for DocEdit {
    const NAME: &'static str = NAME;
    type Output = DocWritten;
}
