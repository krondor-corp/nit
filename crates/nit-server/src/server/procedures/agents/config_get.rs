//! `config_get` — the text of `agents.toml`, to be edited.

use std::fs;
use std::io::ErrorKind;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::agents::ConfigGetOutput;
use nit_core::agents::TEMPLATE;

use crate::server::procedures::revision::Revision;
use crate::server::procedures::{no_input, Ctx, Procedure, ProcedureError};

pub use nit_api::agents::ConfigGet;

#[async_trait]
impl Procedure for ConfigGet {
    fn description() -> &'static str {
        "Returns the text of nit's config for this account (harnesses, agents, and each repo's \
         pickup rules), or a commented starting point when there is none, with a revision to \
         give config_set."
    }

    fn input_schema() -> Value {
        no_input()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ConfigGetOutput, ProcedureError> {
        let path = ctx.state.place.config_file.clone();
        ProcedureError::blocking(move || {
            let on_disk = match fs::read_to_string(&path) {
                Ok(text) => Some(text),
                Err(e) if e.kind() == ErrorKind::NotFound => None,
                Err(e) => return Err(ProcedureError::failed(format!("{}: {e}", path.display()))),
            };
            Ok(ConfigGetOutput {
                path: path.display().to_string(),
                revision: Revision::of(on_disk.as_deref().unwrap_or_default()).to_string(),
                toml: on_disk.unwrap_or_else(|| TEMPLATE.to_string()),
            })
        })
        .await
    }
}
