//! `worktree_attach` — track a worktree made outside nit, where it is,
//! with no agent in it.

use std::path::PathBuf;

use async_trait::async_trait;
use serde_json::Value;

use nit_api::worktrees::WorktreeInfo;
use nit_core::checkout::{Checkout, Stray};

use crate::repos::{same_place, Repo};
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::{Attached, Worktree, WorktreeError};

pub use nit_api::worktrees::WorktreeAttach;

#[async_trait]
impl Procedure for WorktreeAttach {
    fn description() -> &'static str {
        "Tracks a worktree made outside nit (by `git worktree add`, say), where it is, with no \
         agent in it: `path` is any directory in it. Its repo must be registered; the repo's \
         main checkout, a detached HEAD, and a branch nit already tracks are refused. Nothing \
         in it is set up or changed. It is nit's from then on: removing it removes the \
         worktree. worker_spawn on its branch later starts an agent in it."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorktreeInfo, ProcedureError> {
        let (repo, stray) = given(&self.path, ctx).await?;
        let attached = Attached {
            repo: &repo,
            branch: &stray.branch,
            path: &stray.path,
            issue: None,
            worker: None,
        };
        let worktree = Worktree::attach(&attached, &ctx.state.db).await?;
        Ok(WorktreeInfo::from(&worktree))
    }
}

/// The worktree at `path`, made outside nit, and the repo the config declares it of:
/// refused if it is in none, is the main checkout, has no branch, or is
/// on a branch nit already tracks.
pub(crate) async fn given(path: &str, ctx: &Ctx<'_>) -> Result<(Repo, Stray), ProcedureError> {
    let db = &ctx.state.db;
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        return Err(ProcedureError::InvalidParams(format!(
            "`{}` is not an absolute path",
            path.display()
        )));
    }
    let stray = ProcedureError::blocking(move || {
        Checkout::worktree_at(&path).map_err(ProcedureError::failed)
    })
    .await?;
    let repos = Repo::ls(db).await?;
    let Some(repo) = repos
        .into_iter()
        .filter(|repo| repo.home_of().is_none())
        .find(|repo| same_place(repo.path(), stray.checkout.root()))
    else {
        return Err(ProcedureError::Failed(format!(
            "{} is a worktree of {}, which is not a repo the config declares: see `nit repo ls`",
            stray.path.display(),
            stray.checkout.root().display()
        )));
    };
    if Worktree::find_by_branch(repo.name(), &stray.branch, db)
        .await?
        .is_some()
    {
        return Err(WorktreeError::Taken {
            repo: repo.name().clone(),
            branch: stray.branch,
        }
        .into());
    }
    Ok((repo, stray))
}
