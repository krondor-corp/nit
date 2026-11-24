//! `prompt_reset` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::PromptInfo;
use crate::Method;

pub const NAME: &str = "prompt_reset";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct PromptReset {}

impl Method for PromptReset {
    const NAME: &'static str = NAME;
    type Output = PromptInfo;
}
