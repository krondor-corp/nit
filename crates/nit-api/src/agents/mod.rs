//! Agent wire contracts: the harnesses installed on the daemon's
//! machine, the agents made of them, and nit's hooks in each harness.

pub mod config_get;
pub mod config_set;
pub mod hooks;
pub mod ls;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

pub use config_get::{ConfigGet, ConfigGetOutput};
pub use config_set::ConfigSet;
pub use hooks::{AgentHooks, AgentHooksOutput, HooksAction, HooksFile};
pub use ls::{AgentLs, AgentLsOutput};

/// An agent command line installed on the daemon's machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct HarnessInfo {
    pub name: String,
    /// Which command line it is: `claude-code`.
    pub provider: String,
    /// The program: a name on the daemon's PATH, or a path.
    pub bin: String,
    /// The installed version, when the daemon could run it and nit can
    /// work with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// Why nit can't use it: not there, or too old.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub problem: Option<String>,
    /// Its settings file.
    pub settings: String,
    /// `current`, `outdated` or `missing`: nit's hooks in its settings.
    pub hooks: String,
    /// `current`, `outdated` or `missing`: nit's MCP server in its
    /// config. Workers are given it either way.
    pub mcp: String,
}

/// A harness and a model: what a worker runs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct AgentInfo {
    /// What worker_spawn's `agent` takes.
    pub name: String,
    /// Whether a spawn that names no agent gets this one.
    pub default: bool,
    pub harness: String,
    /// Unset means whatever the harness uses by itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The `sh` line a session runs, before the prompt.
    pub line: String,
}
