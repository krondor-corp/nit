//! `issue_get` — one Linear issue, with the documents it links to.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use serde_json::Value;

use nit_api::linear::IssueInfo;
use nit_core::git::git;
use nit_core::names::{IssueId, ProfileName, RepoName};

use super::Found;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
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
/// name carries.
async fn issue_here(
    ctx: &Ctx<'_>,
    path: &str,
) -> Result<(IssueId, Option<RepoName>), ProcedureError> {
    let dir = PathBuf::from(path);
    let (top, branch) =
        ProcedureError::blocking(move || checked_out(&dir).map_err(ProcedureError::Failed)).await?;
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

#[async_trait]
impl Procedure for IssueGet {
    fn description() -> &'static str {
        "Returns a Linear issue: its title, description, state, labels, what blocks it, and \
         the full text of the Linear documents attached to it or linked from its description. \
         `issue` is an id like KRO-12, or a branch name that contains one. With `path` and no \
         `issue`, it is the issue the worktree or branch at that path is for."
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
        let linear = match (&repo, &profile) {
            (Some(repo), None) => ctx.state.linear_in_repo(repo, id.team()).await?,
            _ => {
                ctx.state
                    .linear_for_team(id.team(), profile.as_ref())
                    .await?
            }
        };
        let (issue, documents) = Found::find(&linear, &id).await?;
        Ok(Found::info(issue, documents))
    }
}
