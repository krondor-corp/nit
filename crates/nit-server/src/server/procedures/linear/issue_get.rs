//! `issue_get` — one Linear issue, with the documents it links to.

use std::fs;
use std::path::{Path, PathBuf};

use async_trait::async_trait;
use serde_json::Value;

use nit_api::linear::IssueInfo;
use nit_core::git::git;
use nit_core::names::{IssueId, ProfileName, RepoName};

use super::{linear_for, Found};
use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Caller, Ctx, Procedure, ProcedureError};
use crate::worktrees::Worktree;

pub use nit_api::linear::IssueGet;

/// The top of the checkout `dir` is in, and the branch checked out there.
fn checked_out(dir: &Path) -> Result<(PathBuf, String), String> {
    let top = git(dir, &["rev-parse", "--show-toplevel"]).map_err(|e| e.to_string())?;
    let branch = git(dir, &["rev-parse", "--abbrev-ref", "HEAD"]).map_err(|e| e.to_string())?;
    Ok((PathBuf::from(top.trim()), branch.trim().to_string()))
}

/// The issue the checkout at `path` is for: the one nit recorded when it
/// made the worktree (with the repo it is in), else the one the branch's
/// name carries. In a profile's home, where any number of workers may
/// be, it is the calling worker's own, and nobody else's is guessed at.
async fn issue_here(
    ctx: &Ctx<'_>,
    path: &str,
) -> Result<(IssueId, Option<RepoName>), ProcedureError> {
    let dir = PathBuf::from(path);
    let (dir, checked_out) = ProcedureError::blocking(move || {
        let real = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
        Ok((real, checked_out(&dir)))
    })
    .await?;
    // A checkout inside a home is itself; the home is what is left, even
    // one that is a checkout, or is in one.
    if let Some(home) = Repo::home_around(&dir, &ctx.state.db).await? {
        let inside = matches!(&checked_out, Ok((top, _)) if !home.real_path().starts_with(top));
        if !inside {
            return issue_in_home(ctx, &home).await;
        }
    }
    let (top, branch) = checked_out.map_err(ProcedureError::Failed)?;
    if let Some(worktree) = Worktree::find_by_path(&top, &ctx.state.db).await? {
        if let Some(issue) = worktree.issue() {
            return Ok((issue.clone(), Some(worktree.repo().clone())));
        }
    }
    let issue = IssueId::in_branch(&branch).ok_or_else(|| {
        ProcedureError::Failed(format!(
            "the branch `{branch}` does not name a Linear issue: say which, as in \
             `nit issue get KRO-12`"
        ))
    })?;
    Ok((issue, None))
}

/// The issue a path in `home` is for: the caller's own, if it is a worker
/// there with one.
async fn issue_in_home(
    ctx: &Ctx<'_>,
    home: &Repo,
) -> Result<(IssueId, Option<RepoName>), ProcedureError> {
    if let Caller::Agent(Some(worker)) = ctx.caller {
        let worker = Worktree::find_by_id(worker, &ctx.state.db).await?;
        let issue = worker
            .as_ref()
            .filter(|worker| worker.repo() == home.name())
            .and_then(Worktree::issue);
        if let Some(issue) = issue {
            return Ok((issue.clone(), Some(home.name().clone())));
        }
    }
    Err(ProcedureError::Failed(format!(
        "{} is the home of the profile `{}`, where any number of workers may be on issues of \
         their own: say which, as in `nit issue get KRO-12`",
        home.path().display(),
        home.name()
    )))
}

#[async_trait]
impl Procedure for IssueGet {
    fn description() -> &'static str {
        "Returns a Linear issue: its title, description, state, labels, what blocks it, and \
         the full text of the Linear documents attached to it or linked from its description. \
         `issue` is an id like KRO-12, or a branch name that contains one. With `path` and no \
         `issue`, it is the issue the worktree or branch at that path is for; in a profile's \
         home, the calling worker's own. A worker reaches \
         only the issues of its own Linear profile."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<IssueInfo, ProcedureError> {
        let profile = self
            .profile
            .as_deref()
            .map(ProfileName::parse)
            .transpose()?;
        let (id, repo) = match (&self.issue, &self.path) {
            // A branch name is taken for the id it carries.
            (Some(issue), _) => {
                let id = IssueId::in_branch(issue)
                    .ok_or(())
                    .or_else(|()| IssueId::parse(issue))?;
                (id, None)
            }
            (None, Some(path)) => issue_here(ctx, path).await?,
            (None, None) => {
                return Err(ProcedureError::InvalidParams(
                    "give `issue`, or a `path` whose branch is for one".to_string(),
                ))
            }
        };
        // A worktree nit made is in a repo, and so in its profile.
        let linear = linear_for(ctx, id.team(), profile.as_ref(), repo.as_ref()).await?;
        let (issue, documents) = Found::find(&linear, &id).await?;
        Ok(Found::info(issue, documents))
    }
}
