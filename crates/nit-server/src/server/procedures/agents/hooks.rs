//! `agent_hooks` — nit's hooks and MCP server in each harness's own
//! config.

use std::collections::BTreeMap;
use std::path::PathBuf;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::agents::{AgentHooksOutput, HooksAction, HooksFile};
use nit_core::config::{Hooks, Installed, Mcp};

use super::load;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::agents::AgentHooks;

#[async_trait]
impl Procedure for AgentHooks {
    fn description() -> &'static str {
        "Reports (`status`), installs (`setup`) or removes (`remove`) nit's hooks and nit's \
         MCP server in the config of every harness on the daemon's machine. The hooks are how \
         a worker's session reports what its agent is doing; the MCP server gives every \
         session of the harness nit's tools (required for workers whose harness cannot be \
         given it on its command line). Everything else is left as it was, and setup is safe \
         to repeat."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<AgentHooksOutput, ProcedureError> {
        let paths = ctx.state.paths.clone();
        ProcedureError::blocking(move || {
            // Harnesses that share a config directory share a file: it is
            // changed once.
            let mut files: BTreeMap<PathBuf, (Hooks, Mcp, Vec<String>)> = BTreeMap::new();
            for (name, harness) in load(&paths.config_file())?.harnesses() {
                let hooks = Hooks::load(harness).map_err(ProcedureError::failed)?;
                let mcp = Mcp::load(harness, &paths).map_err(ProcedureError::failed)?;
                files
                    .entry(hooks.path().to_path_buf())
                    .or_insert_with(|| (hooks, mcp, Vec::new()))
                    .2
                    .push(name.to_string());
            }
            let mut reports = Vec::new();
            for (file, (mut hooks, mut mcp, harnesses)) in files {
                let (hooks_were, mcp_was) = (hooks.installed(), mcp.installed());
                // Under `dry_run` the hooks are changed in memory only and
                // the MCP server not at all: what would change is read
                // from how they are.
                let changed = match (self.action, self.dry_run) {
                    (HooksAction::Status, _) => false,
                    (HooksAction::Setup, true) => {
                        hooks.install().map_err(ProcedureError::failed)?
                            || mcp_was != Installed::Current
                    }
                    (HooksAction::Remove, true) => hooks.remove() || mcp_was != Installed::Missing,
                    (HooksAction::Setup, false) => {
                        let hooks_changed = hooks.install().map_err(ProcedureError::failed)?;
                        if hooks_changed {
                            hooks.save().map_err(ProcedureError::failed)?;
                        }
                        mcp.install().map_err(ProcedureError::failed)? || hooks_changed
                    }
                    (HooksAction::Remove, false) => {
                        let hooks_changed = hooks.remove();
                        if hooks_changed {
                            hooks.save().map_err(ProcedureError::failed)?;
                        }
                        mcp.remove().map_err(ProcedureError::failed)? || hooks_changed
                    }
                };
                let (hooks_now, mcp_now) = if self.dry_run {
                    (hooks_were, mcp_was)
                } else {
                    (hooks.installed(), mcp.installed())
                };
                reports.push(HooksFile {
                    harnesses,
                    path: file.display().to_string(),
                    hooks: hooks_now.word().to_string(),
                    mcp_path: mcp.path().display().to_string(),
                    mcp: mcp_now.word().to_string(),
                    changed,
                });
            }
            Ok(AgentHooksOutput {
                files: reports,
                dry_run: self.dry_run,
            })
        })
        .await
    }
}
