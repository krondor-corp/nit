//! `agent_hooks` wire contract: method name, input, and output.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::Method;

pub const NAME: &str = "agent_hooks";

/// What to do about nit's hooks in each harness's settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum HooksAction {
    /// Change nothing; say how they are.
    Status,
    /// Put them in, replacing any an older nit wrote.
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

/// One settings file, and the harnesses that keep their settings in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HooksFile {
    pub harnesses: Vec<String>,
    pub path: String,
    /// `current`, `outdated` or `missing`: how the hooks are now.
    pub hooks: String,
    /// Whether the file was (or, under `dry_run`, would be) changed.
    pub changed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentHooksOutput {
    pub files: Vec<HooksFile>,
    pub dry_run: bool,
}
