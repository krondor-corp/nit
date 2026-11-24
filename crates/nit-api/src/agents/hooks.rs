//! `agent_hooks` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "agent_hooks";

/// What to do about nit's hooks and MCP server in each harness's config.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HooksAction {
    /// Change nothing; say how they are.
    Status,
    /// Put them in, replacing what an older nit put there.
    Setup,
    /// Take them out, and nothing else.
    Remove,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct AgentHooks {
    pub action: HooksAction,
    /// Say what would change without changing it.
    #[serde(default)]
    pub dry_run: bool,
}

impl Method for AgentHooks {
    const NAME: &'static str = NAME;
    type Output = AgentHooksOutput;
}

/// One harness config directory, and the harnesses that share it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HooksFile {
    pub harnesses: Vec<String>,
    /// The settings file the hooks are in.
    pub path: String,
    /// `current`, `outdated` or `missing`: how the hooks are now.
    pub hooks: String,
    /// The file the harness lists its MCP servers in.
    pub mcp_path: String,
    /// `current`, `outdated` or `missing`: nit's MCP server there now.
    pub mcp: String,
    /// Whether anything was (or, under `dry_run`, would be) changed.
    pub changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentHooksOutput {
    pub files: Vec<HooksFile>,
    pub dry_run: bool,
}
