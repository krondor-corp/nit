//! `issue_get` — one Linear issue, with the documents it links to.

use std::path::{Path, PathBuf};

use async_trait::async_trait;
use serde_json::Value;
use tokio::task::spawn_blocking;

use nit_api::linear::IssueInfo;
use nit_core::git::git;

use super::{find_issue, issue_info};
use crate::linear::identifier::extract_linear_identifier;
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
/// made the worktree, else the one the branch's name contains.
async fn issue_here(ctx: &Ctx<'_>, path: &str) -> Result<String, ProcedureError> {
    let dir = PathBuf::from(path);
    let (top, branch) = spawn_blocking(move || checked_out(&dir))
        .await
        .map_err(|e| ProcedureError::Internal(e.to_string()))?
        .map_err(ProcedureError::Failed)?;
    if let Some(issue) = Worktree::find_by_path(&ctx.state.db, &top)
        .await?
        .and_then(|worktree| worktree.issue().map(str::to_string))
    {
        return Ok(issue);
    }
    extract_linear_identifier(&branch).ok_or_else(|| {
        ProcedureError::Failed(format!(
            "the branch `{branch}` does not name a Linear issue: say which, as in \
             `nit issue show KRO-12`"
        ))
    })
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
        let identifier = match (&self.issue, &self.path) {
            (Some(issue), _) => issue.clone(),
            (None, Some(path)) => issue_here(ctx, path).await?,
            (None, None) => {
                return Err(ProcedureError::InvalidParams(
                    "give `issue`, or a `path` whose branch is for one".to_string(),
                ))
            }
        };
        let (issue, documents) = find_issue(ctx, &identifier, self.connection.as_deref()).await?;
        Ok(issue_info(issue, documents))
    }
}
