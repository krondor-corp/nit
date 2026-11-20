//! Repo procedures: the checkouts on the server's machine that work is
//! spawned in.

pub mod add;
pub mod ls;
pub mod rm;

use nit_api::repos::RepoInfo;

use super::{timestamp, ProcedureError};
use crate::repos::{Repo, RepoError};

fn info(repo: &Repo) -> RepoInfo {
    RepoInfo {
        name: repo.name().to_string(),
        path: repo.path().to_string_lossy().to_string(),
        created_at: timestamp(repo.created_at()),
    }
}

impl From<RepoError> for ProcedureError {
    fn from(e: RepoError) -> Self {
        match e {
            RepoError::Database(e) => ProcedureError::Internal(e.to_string()),
            RepoError::InvalidName(_) => ProcedureError::InvalidParams(e.to_string()),
            other => ProcedureError::Failed(other.to_string()),
        }
    }
}
