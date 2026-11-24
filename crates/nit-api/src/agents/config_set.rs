//! `config_set` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::AgentLsOutput;
use crate::Method;

pub const NAME: &str = "config_set";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct ConfigSet {
    /// The whole of the new `agents.toml`.
    pub toml: String,
    /// The `revision` config_get gave when this text was read. Omit to
    /// replace whatever is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect_revision: Option<String>,
}

impl Method for ConfigSet {
    const NAME: &'static str = NAME;
    type Output = AgentLsOutput;
}
