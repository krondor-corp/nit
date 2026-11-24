//! Repo procedures: the checkouts on the server's machine that work is
//! spawned in.

pub mod add;
pub mod ls;
pub mod rm;

use std::path::PathBuf;

use tokio::task::spawn_blocking;

use nit_api::repos::RepoInfo;
use nit_core::Repo as Checkout;

use super::{timestamp, Ctx, ProcedureError};
use crate::repos::{Repo, RepoError};

/// The registered repo a call is about: the one named, else the one the
/// directory `path` is in. With `register`, a checkout that isn't
/// registered yet is, under its directory's name, so that making a
/// worktree works in any repository.
pub async fn resolve(
    ctx: &Ctx<'_>,
    repo: Option<&str>,
    path: Option<&str>,
    register: bool,
) -> Result<Repo, ProcedureError> {
    let db = &ctx.state.db;
    if let Some(name) = repo {
        return Ok(Repo::find(db, name).await?);
    }
    let Some(path) = path else {
        return Err(ProcedureError::InvalidParams(
            "give `repo`, or a `path` inside one".to_string(),
        ));
    };
    let dir = PathBuf::from(path);
    if !dir.is_absolute() {
        return Err(ProcedureError::InvalidParams(format!(
            "path: `{path}` is not absolute (it is a path on the daemon's machine)"
        )));
    }
    let checkout = spawn_blocking(move || Checkout::discover(&dir))
        .await
        .map_err(|e| ProcedureError::Internal(e.to_string()))?
        .map_err(|e| ProcedureError::Failed(e.to_string()))?;
    let root = checkout.root();
    if let Some(repo) = Repo::find_by_path(db, root).await? {
        return Ok(repo);
    }
    if !register {
        return Err(ProcedureError::Failed(format!(
            "{} is not a registered repo: see `nit repo ls`",
            root.display()
        )));
    }
    let name = root
        .file_name()
        .map(|name| name.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    Repo::add(db, &name, root).await.map_err(|e| {
        ProcedureError::Failed(format!(
            "{} is not a registered repo, and could not be registered as `{name}` ({e}): \
             name it with `nit repo add <name> {}`",
            root.display(),
            root.display()
        ))
    })
}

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
