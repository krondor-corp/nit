//! Agent procedures: the harnesses on this machine, the agents made of
//! them, and nit's hooks in each harness's settings.
//!
//! All of it is files on the daemon's machine (`agents.toml`, and each
//! harness's own settings), read and written here so that a command
//! never touches them itself.

pub mod config_get;
pub mod config_set;
pub mod hooks;
pub mod ls;

use std::path::Path;

use sha2::{Digest, Sha256};
use tokio::task::{spawn_blocking, JoinError};

use nit_api::agents::{AgentInfo, AgentLsOutput, HarnessInfo};
use nit_core::hooks as settings;
use nit_core::Agents;

use super::ProcedureError;

/// Run file and process work off the async threads.
async fn blocking<T, F>(work: F) -> Result<T, ProcedureError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, ProcedureError> + Send + 'static,
{
    spawn_blocking(work)
        .await
        .unwrap_or_else(|e: JoinError| Err(ProcedureError::Internal(e.to_string())))
}

fn failed(e: impl ToString) -> ProcedureError {
    ProcedureError::Failed(e.to_string())
}

/// What names a file's text, to tell whether it changed.
fn revision(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// Everything `agent_ls` says. Runs each harness for its version.
fn listing(agents: &Agents) -> Result<AgentLsOutput, ProcedureError> {
    let mut harnesses = Vec::new();
    for (name, harness) in agents.harnesses() {
        let file = settings::settings_of(harness).map_err(failed)?;
        let (version, problem) = match harness.check() {
            Ok(version) => (Some(version.to_string()), None),
            Err(e) => (None, Some(e.to_string())),
        };
        let hooks = settings::installed(&settings::read(&file).map_err(failed)?);
        harnesses.push(HarnessInfo {
            name: name.to_string(),
            provider: harness.provider().name().to_string(),
            bin: harness.bin().to_string(),
            version,
            problem,
            settings: file.display().to_string(),
            hooks: hooks.word().to_string(),
        });
    }
    let listed = agents
        .agents()
        .map(|(name, agent)| AgentInfo {
            name: name.to_string(),
            default: name == agents.default_name(),
            harness: agent.harness().to_string(),
            model: agent.model().map(str::to_string),
            line: agents.line(agent),
        })
        .collect();
    Ok(AgentLsOutput {
        path: agents.path().display().to_string(),
        harnesses,
        agents: listed,
    })
}

fn load(path: &Path) -> Result<Agents, ProcedureError> {
    Agents::load_from(path).map_err(failed)
}
