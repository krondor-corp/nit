//! Worktree procedures: making, listing and removing the worktrees nit
//! tracks. Starting an agent in one is `worker_spawn` ([`super::workers`]).

pub mod create;
pub mod ls;
pub mod rm;

use nit_api::worktrees::{WorktreeInfo, WorktreeState};

use super::{timestamp, ProcedureError};
use crate::worktrees::spawn::RemoveError;
use crate::worktrees::{Worktree, WorktreeError};

pub(super) fn info(worker: &Worktree) -> WorktreeInfo {
    WorktreeInfo {
        id: worker.id().to_string(),
        repo: worker.repo().to_string(),
        branch: worker.branch().to_string(),
        base: worker.base().map(str::to_string),
        parent: worker.parent().map(str::to_string),
        issue: worker.issue().map(str::to_string),
        picked_up: worker.picked_up(),
        agent: worker.agent().map(str::to_string),
        state: worker.state(),
        phase: worker.phase(),
        activity: worker.activity(),
        error: worker.error().map(str::to_string),
        path: worker.path().map(|p| p.to_string_lossy().to_string()),
        mux: worker.mux().map(str::to_string),
        session: worker.session().map(str::to_string),
        created_at: timestamp(worker.created_at()),
        updated_at: timestamp(worker.updated_at()),
    }
}

pub(super) fn state_name(state: WorktreeState) -> &'static str {
    match state {
        WorktreeState::Starting => "starting",
        WorktreeState::Ready => "ready",
        WorktreeState::Running => "running",
        WorktreeState::Failed => "failed",
        WorktreeState::Exited => "exited",
    }
}

impl From<WorktreeError> for ProcedureError {
    fn from(e: WorktreeError) -> Self {
        match e {
            WorktreeError::Database(e) => ProcedureError::Internal(e.to_string()),
            WorktreeError::InvalidBranch(_) => ProcedureError::InvalidParams(e.to_string()),
            other => ProcedureError::Failed(other.to_string()),
        }
    }
}

impl From<RemoveError> for ProcedureError {
    fn from(e: RemoveError) -> Self {
        match e {
            RemoveError::Database(e) => ProcedureError::Internal(e.to_string()),
            other => ProcedureError::Failed(other.to_string()),
        }
    }
}
