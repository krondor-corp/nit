//! `agent_ls` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::{AgentInfo, HarnessInfo};
use crate::Method;

pub const NAME: &str = "agent_ls";

#[derive(Debug, Clone, Default, Serialize, Deserialize, JsonSchema)]
pub struct AgentLs {}

impl Method for AgentLs {
    const NAME: &'static str = NAME;
    type Output = AgentLsOutput;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentLsOutput {
    /// The file these come from, on the daemon's machine, whether or not
    /// it exists.
    pub path: String,
    pub harnesses: Vec<HarnessInfo>,
    pub agents: Vec<AgentInfo>,
}
