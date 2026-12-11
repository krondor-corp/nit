//! Agent procedures: the harnesses on this machine, the agents made of
//! them, and nit's hooks in each harness's settings.
//!
//! All of it is files on the daemon's machine (`config.toml`, and each
//! harness's own settings), read and written here so that a command
//! never touches them itself.

pub mod config_get;
pub mod config_set;
pub mod hooks;
pub mod ls;

use std::path::Path;

use nit_api::agents::{AgentInfo, AgentLsOutput, HarnessInfo};
use nit_core::config::{Config, Hooks, Mcp};
use nit_core::paths::AppPaths;

use super::ProcedureError;

/// Everything `agent_ls` says. Runs each harness for its version.
fn listing(config: &Config, paths: &AppPaths) -> Result<AgentLsOutput, ProcedureError> {
    let mut harnesses = Vec::new();
    for (name, harness) in config.harnesses() {
        let hooks = Hooks::load(harness).map_err(ProcedureError::failed)?;
        let mcp = Mcp::load(harness, paths).map_err(ProcedureError::failed)?;
        let (version, problem) = match harness.check() {
            Ok(version) => (
                Some(version.to_string()),
                harness.key().err().map(|e| e.to_string()),
            ),
            Err(e) => (None, Some(e.to_string())),
        };
        harnesses.push(HarnessInfo {
            name: name.to_string(),
            provider: harness.provider().name().to_string(),
            bin: harness.bin().to_string(),
            version,
            problem,
            settings: hooks.path().display().to_string(),
            hooks: hooks.installed().word().to_string(),
            mcp: mcp.installed().word().to_string(),
        });
    }
    let agents = config
        .agents()
        .map(|(name, agent)| AgentInfo {
            name: name.to_string(),
            default: name == config.default_name(),
            harness: agent.harness().to_string(),
            model: agent.model().map(str::to_string),
            line: config.line(agent),
        })
        .collect();
    Ok(AgentLsOutput {
        path: config.path().display().to_string(),
        harnesses,
        agents,
    })
}

fn load(path: &Path) -> Result<Config, ProcedureError> {
    Config::load_from(path).map_err(ProcedureError::failed)
}
