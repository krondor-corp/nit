//! Worktree procedures: making (or being given), listing and removing
//! the worktrees nit tracks. Starting an agent in one is `worker_spawn` ([`super::workers`]).

pub mod attach;
pub mod create;
pub mod diff;
pub mod ls;
pub mod rm;
pub mod strays;

use nit_api::worktrees::{PrInfo, WorktreeInfo};

use super::{timestamp, ProcedureError};
use crate::worktrees::{RemoveError, Worktree, WorktreeError};

impl From<&Worktree> for WorktreeInfo {
    fn from(worktree: &Worktree) -> Self {
        WorktreeInfo {
            id: worktree.id().to_string(),
            repo: worktree.repo().to_string(),
            branch: worktree.branch().to_string(),
            home_of: worktree.home_of().map(ToString::to_string),
            base: worktree.base().map(str::to_string),
            parent: worktree.parent().map(ToString::to_string),
            issue: worktree.issue().map(ToString::to_string),
            picked_up: worktree.picked_up(),
            agent: worktree.agent().map(ToString::to_string),
            harness: worktree.run().map(|run| run.harness),
            harness_session: worktree.harness_session().map(|id| id.to_string()),
            state: worktree.state(),
            phase: worktree.phase(),
            activity: worktree.activity(),
            error: worktree.error().map(str::to_string),
            path: worktree.path().map(|p| p.to_string_lossy().to_string()),
            mux: worktree.mux().map(str::to_string),
            session: worktree.session().map(str::to_string),
            pr_mode: worktree.pr_mode(),
            last_commit: None,
            step: None,
            pr: worktree.pr().map(|pr| PrInfo {
                number: pr.number,
                url: pr.url,
                draft: pr.draft,
                state: pr.state,
            }),
            created_at: timestamp(worktree.created_at()),
            updated_at: timestamp(worktree.updated_at()),
        }
    }
}

impl From<WorktreeError> for ProcedureError {
    fn from(e: WorktreeError) -> Self {
        match e {
            WorktreeError::Database(e) => ProcedureError::internal(e),
            other => ProcedureError::failed(other),
        }
    }
}

impl From<RemoveError> for ProcedureError {
    fn from(e: RemoveError) -> Self {
        match e {
            RemoveError::Database(e) => ProcedureError::internal(e),
            other => ProcedureError::failed(other),
        }
    }
}
