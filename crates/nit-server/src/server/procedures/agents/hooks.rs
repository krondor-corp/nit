//! `agent_hooks` — nit's hooks in each harness's own settings.

use std::collections::BTreeMap;
use std::path::PathBuf;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::agents::{AgentHooksOutput, HooksAction, HooksFile};
use nit_core::hooks as settings;
use nit_core::hooks::HooksError;

use super::{blocking, failed, load};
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
        if self.action != HooksAction::Status {
            ctx.owner_only("change a harness's settings")?;
        }
        let path = ctx.state.place.agents_file.clone();
        blocking(move || {
            // Harnesses that share a config directory share a file: it is
            // changed once.
            let mut files: BTreeMap<PathBuf, Vec<String>> = BTreeMap::new();
            for (name, harness) in load(&path)?.harnesses() {
                files
                    .entry(settings::settings_of(harness).map_err(failed)?)
                    .or_default()
                    .push(name.to_string());
            }
            let mut reports = Vec::new();
            for (file, harnesses) in files {
                let before = settings::read(&file).map_err(failed)?;
                let mut after = before.clone();
                match self.action {
                    HooksAction::Status => {}
                    HooksAction::Setup => {
                        settings::install(&mut after).ok_or_else(|| {
                            failed(HooksError::Unreadable {
                                path: file.clone(),
                                msg: "its `hooks` is not a table of events".to_string(),
                            })
                        })?;
                    }
                    HooksAction::Remove => settings::remove(&mut after),
                }
                let changed = after != before;
                if changed && !self.dry_run {
                    settings::write(&file, &after).map_err(failed)?;
                }
                let shown = if self.dry_run { &before } else { &after };
                reports.push(HooksFile {
                    harnesses,
                    path: file.display().to_string(),
                    hooks: settings::installed(shown).word().to_string(),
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
