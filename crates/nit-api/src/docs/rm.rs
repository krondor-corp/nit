//! `doc_rm` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "doc_rm";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct DocRm {
    pub path: String,
    /// Only delete if the document is at exactly this version.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect_version: Option<i64>,
}

impl Method for DocRm {
    const NAME: &'static str = NAME;
    type Output = DocRmOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct DocRmOutput {
    pub path: String,
    /// The version the deletion was recorded as.
    pub version: i64,
}
