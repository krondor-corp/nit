//! `prompt_set` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::PromptInfo;
use crate::Method;

pub const NAME: &str = "prompt_set";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct PromptSet {
    /// The whole of the new template.
    pub text: String,
    /// The `revision` prompt_get gave when this text was read. Omit to
    /// replace whatever is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect_revision: Option<String>,
}

impl Method for PromptSet {
    const NAME: &'static str = NAME;
    type Output = PromptInfo;
}
