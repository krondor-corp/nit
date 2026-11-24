//! `agent_config` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "agent_config";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct AgentConfig {}

impl Method for AgentConfig {
    const NAME: &'static str = NAME;
    type Output = AgentConfigOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentConfigOutput {
    /// The file, on the daemon's machine.
    pub path: String,
    /// Its text; a commented starting point when there is no file yet.
    pub toml: String,
    /// Names what is on disk now. Give it back to agent_configure, and a
    /// change made in the meantime is refused, not overwritten.
    pub revision: String,
}
