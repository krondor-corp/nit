//! `config_set` — replace `config.toml`, if the new one reads.

use std::fs;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::agents::AgentLsOutput;
use nit_core::config::Config;

use super::listing;
use crate::repos::{same_place, Repo, RepoError};
use crate::server::procedures::revision::Revision;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::agents::ConfigSet;

#[async_trait]
impl Procedure for ConfigSet {
    fn description() -> &'static str {
        "Replaces nit's config for this user with `toml`, after checking it whole: a mistake \
         is refused and nothing changes. Pass the `expect_revision` config_get gave so that a \
         change made in the meantime is refused too. Repos it declares are reconciled at once: cloned, \
         registered, or forgotten. Returns what agent_ls would."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<AgentLsOutput, ProcedureError> {
        let paths = ctx.state.paths.clone();
        let path = paths.config_file();
        let config = Config::parse(&path, &self.toml).map_err(ProcedureError::failed)?;
        // A repo it declares at one path that nit has at another is a
        // mistake in the config, though only nit's records show it.
        for (name, _, declared) in config.declared() {
            if let Some(repo) = Repo::find_by_name(name, &ctx.state.db).await? {
                if !same_place(repo.path(), declared) {
                    return Err(ProcedureError::failed(format!(
                        "{}: {}",
                        path.display(),
                        RepoError::Elsewhere {
                            name: name.clone(),
                            declared: declared.display().to_string(),
                            registered: repo.path().display().to_string(),
                        }
                    )));
                }
            }
        }
        let listed = ProcedureError::blocking(move || {
            if let Some(expected) = &self.expect_revision {
                let on_disk = fs::read_to_string(&path).unwrap_or_default();
                if !Revision::of(&on_disk).is(expected) {
                    return Err(ProcedureError::failed(format!(
                        "{} changed since it was read: read it again",
                        path.display()
                    )));
                }
            }
            let agents = Config::save(&path, &self.toml).map_err(ProcedureError::failed)?;
            listing(&agents, &paths)
        })
        .await?;
        ctx.state.declared.changed();
        Ok(listed)
    }
}
