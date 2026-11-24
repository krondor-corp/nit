//! `agent_hooks` — nit's hooks in each harness's own settings.

use std::collections::BTreeMap;
use std::path::PathBuf;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::agents::{AgentHooksOutput, HooksAction, HooksFile};
use nit_core::config::Hooks;

use super::load;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::agents::AgentHooks;

#[async_trait]
impl Procedure for AgentHooks {
    fn description() -> &'static str {
        "Reports (`status`), installs (`setup`) or removes (`remove`) nit's hooks in the \
         settings of every harness on the daemon's machine. The hooks are how a worker's \
         session reports what its agent is doing. Everything else in a settings file is left \
         as it was, and setup is safe to repeat."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<AgentHooksOutput, ProcedureError> {
        let path = ctx.state.place.config_file.clone();
        ProcedureError::blocking(move || {
            // Harnesses that share a config directory share a file: it is
            // changed once.
            let mut files: BTreeMap<PathBuf, (Hooks, Vec<String>)> = BTreeMap::new();
            for (name, harness) in load(&path)?.harnesses() {
                let hooks = Hooks::load(harness).map_err(ProcedureError::failed)?;
                files
                    .entry(hooks.path().to_path_buf())
                    .or_insert_with(|| (hooks, Vec::new()))
                    .1
                    .push(name.to_string());
            }
            let mut reports = Vec::new();
            for (file, (mut hooks, harnesses)) in files {
                let was = hooks.installed();
                let changed = match self.action {
                    HooksAction::Status => false,
                    HooksAction::Setup => hooks.install().map_err(ProcedureError::failed)?,
                    HooksAction::Remove => hooks.remove(),
                };
                if changed && !self.dry_run {
                    hooks.save().map_err(ProcedureError::failed)?;
                }
                let now = if self.dry_run { was } else { hooks.installed() };
                reports.push(HooksFile {
                    harnesses,
                    path: file.display().to_string(),
                    hooks: now.word().to_string(),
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
