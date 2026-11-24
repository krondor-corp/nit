//! `prompt_get` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::PromptInfo;
use crate::Method;

pub const NAME: &str = "prompt_get";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct PromptGet {}

impl Method for PromptGet {
    const NAME: &'static str = NAME;
    type Output = PromptInfo;
}
