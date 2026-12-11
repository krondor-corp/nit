//! Repo procedures: the checkouts on this machine that worktrees are
//! made in.

pub mod add;
pub mod issues;
pub mod ls;
pub mod prune;
pub mod rm;

use std::path::PathBuf;

use nit_api::repos::RepoInfo;
use nit_core::checkout::Checkout;
use nit_core::names::RepoName;

use super::{timestamp, Ctx, ProcedureError};
use crate::repos::{Repo, RepoError};

impl From<&Repo> for RepoInfo {
    fn from(repo: &Repo) -> Self {
        RepoInfo {
            name: repo.name().to_string(),
            path: repo.path().to_string_lossy().to_string(),
            created_at: timestamp(repo.created_at()),
            origin: None,
            trouble: None,
        }
    }
}

impl From<RepoError> for ProcedureError {
    fn from(e: RepoError) -> Self {
        match e {
            RepoError::Database(e) => ProcedureError::internal(e),
            other => ProcedureError::failed(other),
        }
    }
}

/// The repo a call is about, as calls say it: by name, or by a
/// directory inside its checkout on the daemon's machine.
pub struct RepoRef<'a> {
    pub repo: Option<&'a str>,
    pub path: Option<&'a str>,
}

impl RepoRef<'_> {
    /// The registered repo this names.
    pub async fn resolve(&self, ctx: &Ctx<'_>) -> Result<Repo, ProcedureError> {
        match self.find(ctx).await? {
            Found::Repo(repo) => Ok(repo),
            Found::Checkout(checkout) => Err(ProcedureError::Failed(format!(
                "{} is not a registered repo: see `nit repo ls`",
                checkout.root().display()
            ))),
        }
    }

    /// The registered repo this names; a checkout that isn't registered
    /// yet is, under its directory's name, so that making a worktree
    /// works in any repository.
    pub async fn resolve_or_register(&self, ctx: &Ctx<'_>) -> Result<Repo, ProcedureError> {
        let checkout = match self.find(ctx).await? {
            Found::Repo(repo) => return Ok(repo),
            Found::Checkout(checkout) => checkout,
        };
        let root = checkout.root();
        let directory = root
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let unnamed = |why: String| {
            ProcedureError::Failed(format!(
                "{} is not a registered repo, and could not be registered as `{directory}` \
                 ({why}): name it with `nit repo add <name> {}`",
                root.display(),
                root.display()
            ))
        };
        let name = RepoName::parse(&directory).map_err(|e| unnamed(e.to_string()))?;
        Repo::create(&name, root, &ctx.state.db)
            .await
            .map_err(|e| unnamed(e.to_string()))
    }

    async fn find(&self, ctx: &Ctx<'_>) -> Result<Found, ProcedureError> {
        let db = &ctx.state.db;
        if let Some(name) = self.repo {
            let name = RepoName::parse(name)?;
            return Ok(Found::Repo(Repo::named(&name, db).await?));
        }
        let Some(path) = self.path else {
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
        let checkout = ProcedureError::blocking(move || {
            Checkout::discover(&dir).map_err(ProcedureError::failed)
        })
        .await?;
        Ok(match Repo::find_by_path(checkout.root(), db).await? {
            Some(repo) => Found::Repo(repo),
            None => Found::Checkout(checkout),
        })
    }
}

/// What a [`RepoRef`] turned out to name.
enum Found {
    Repo(Repo),
    /// A checkout nit has not been told about.
    Checkout(Checkout),
}
