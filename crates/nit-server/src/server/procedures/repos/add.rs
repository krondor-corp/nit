//! `repo_add` — register a checkout on this machine.

use std::path::PathBuf;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::repos::RepoInfo;
use nit_core::checkout::Checkout;
use nit_core::names::RepoName;

use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::repos::RepoAdd;

#[async_trait]
impl Procedure for RepoAdd {
    fn description() -> &'static str {
        "Registers a git checkout on the daemon's machine as a repo, by name, so worktrees can \
         be made in it. `path` is absolute and may be anywhere inside the checkout; the repo is \
         its main checkout. Nothing is cloned or changed."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<RepoInfo, ProcedureError> {
        let name = RepoName::parse(&self.name)?;
        let path = PathBuf::from(&self.path);
        if !path.is_absolute() {
            return Err(ProcedureError::InvalidParams(format!(
                "path: `{}` is not absolute (it is a path on the daemon's machine)",
                self.path
            )));
        }
        // Asking git about a directory that isn't there fails as "could
        // not run git", which says nothing about the path.
        if !path.is_dir() {
            return Err(ProcedureError::Failed(format!(
                "{} is not a directory on the daemon's machine",
                self.path
            )));
        }
        let checkout = ProcedureError::blocking(move || {
            Checkout::discover(&path).map_err(ProcedureError::failed)
        })
        .await?;
        let repo = Repo::create(&name, checkout.root(), &ctx.state.db).await?;
        Ok(RepoInfo::from(&repo))
    }
}
