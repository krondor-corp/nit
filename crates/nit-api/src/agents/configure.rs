//! `agent_configure` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::AgentLsOutput;
use crate::Method;

pub const NAME: &str = "agent_configure";

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AgentConfigure {
    /// The whole of the new `agents.toml`.
    pub toml: String,
    /// The `revision` agent_config gave when this text was read. Omit to
    /// replace whatever is there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expect_revision: Option<String>,
}

impl Method for AgentConfigure {
    const NAME: &'static str = NAME;
    type Output = AgentLsOutput;
}
