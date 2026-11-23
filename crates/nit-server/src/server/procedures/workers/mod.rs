//! Worker procedures: spawning work on the server, and seeing and
//! reaching what is running.

pub mod ls;
pub mod report;
pub mod rm;
pub mod send;
pub mod spawn;

use nit_api::workers::{WorkerInfo, WorkerState};

use super::{timestamp, ProcedureError};
use crate::workers::spawn::RemoveError;
use crate::workers::{Worker, WorkerError};

fn info(worker: &Worker) -> WorkerInfo {
    WorkerInfo {
        id: worker.id().to_string(),
        repo: worker.repo().to_string(),
        branch: worker.branch().to_string(),
        base: worker.base().map(str::to_string),
        parent: worker.parent().map(str::to_string),
        agent: worker.agent().map(str::to_string),
        state: worker.state(),
        phase: worker.phase(),
        activity: worker.activity(),
        error: worker.error().map(str::to_string),
        path: worker.path().map(|p| p.to_string_lossy().to_string()),
        mux: worker.mux().to_string(),
        session: worker.session().map(str::to_string),
        created_at: timestamp(worker.created_at()),
        updated_at: timestamp(worker.updated_at()),
    }
}

fn state_name(state: WorkerState) -> &'static str {
    match state {
        WorkerState::Starting => "starting",
        WorkerState::Running => "running",
        WorkerState::Failed => "failed",
        WorkerState::Exited => "exited",
    }
}

impl From<WorkerError> for ProcedureError {
    fn from(e: WorkerError) -> Self {
        match e {
            WorkerError::Database(e) => ProcedureError::Internal(e.to_string()),
            WorkerError::InvalidBranch(_) => ProcedureError::InvalidParams(e.to_string()),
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
