//! `repo_add` — register a checkout on the server's machine.

use std::path::PathBuf;

use async_trait::async_trait;
use serde_json::Value;
use tokio::task::spawn_blocking;

use nit_api::repos::RepoInfo;
use nit_core::Repo as Checkout;

use super::info;
use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::repos::RepoAdd;

#[async_trait]
impl Procedure for RepoAdd {
    fn description() -> &'static str {
        "Registers a git checkout on the server's machine as a repo, by name, so workers can be \
         spawned in it. `path` is absolute and may be anywhere inside the checkout; the repo is \
         its main checkout. Nothing is cloned or changed."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<RepoInfo, ProcedureError> {
        let path = PathBuf::from(&self.path);
        if !path.is_absolute() {
            return Err(ProcedureError::InvalidParams(format!(
                "path: `{}` is not absolute (it is a path on the server's machine)",
                self.path
            )));
        }
        // Asking git about a directory that isn't there fails as "could not
        // run git", which says nothing about the path.
        if !path.is_dir() {
            return Err(ProcedureError::Failed(format!(
                "{} is not a directory on the server's machine",
                self.path
            )));
        }
        let checkout = spawn_blocking(move || Checkout::discover(&path))
            .await
            .map_err(|e| ProcedureError::Internal(e.to_string()))?
            .map_err(|e| ProcedureError::Failed(e.to_string()))?;
        let repo = Repo::add(
            &ctx.state.db,
            ctx.workspace.id(),
            &self.name,
            checkout.root(),
        )
        .await?;
        Ok(info(&repo))
    }
}
