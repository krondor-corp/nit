//! Repos: the checkouts on the server's machine that work is spawned in.
//!
//! A repo is registered by name. It is not identified by its remote URL:
//! two clones of one remote are two repos.

use std::path::Path;

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::db::Database;

const COLUMNS: &str = "id, name, path, created_at";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Repo {
    id: Uuid,
    name: String,
    path: String,
    created_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum RepoError {
    #[error("`{0}` is not a repo name: use lowercase letters, digits and single dashes")]
    InvalidName(String),
    #[error("there is already a repo `{0}`")]
    Taken(String),
    #[error("no repo `{0}`: see `nit repo ls`")]
    NotFound(String),
    #[error("nit tracks {workers} worktree(s) in `{name}`: remove them first (`nit wt ls --repo {name}`)")]
    InUse { name: String, workers: i64 },
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

impl Repo {
    pub fn id(&self) -> Uuid {
        self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// The main checkout's directory.
    pub fn path(&self) -> &Path {
        Path::new(&self.path)
    }

    pub fn created_at(&self) -> &DateTime<Utc> {
        &self.created_at
    }

    /// Register the checkout at `root` as `name`. `root` is taken as
    /// given: the caller has already found the checkout's root.
    pub async fn add(db: &Database, name: &str, root: &Path) -> Result<Self, RepoError> {
        if !is_slug(name) {
            return Err(RepoError::InvalidName(name.to_string()));
        }
        let mut tx = db.begin().await?;
        let taken: Option<i64> = sqlx::query_scalar("SELECT 1 FROM repos WHERE name = ?")
            .bind(name)
            .fetch_optional(&mut *tx)
            .await?;
        if taken.is_some() {
            return Err(RepoError::Taken(name.to_string()));
        }
        let repo = sqlx::query_as(&format!(
            "INSERT INTO repos (id, name, path, created_at) \
             VALUES (?, ?, ?, ?) RETURNING {COLUMNS}"
        ))
        .bind(Uuid::new_v4())
        .bind(name)
        .bind(root.to_string_lossy().as_ref())
        .bind(Utc::now())
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(repo)
    }

    pub async fn find(db: &Database, name: &str) -> Result<Self, RepoError> {
        sqlx::query_as(&format!("SELECT {COLUMNS} FROM repos WHERE name = ?"))
            .bind(name)
            .fetch_optional(&**db)
            .await?
            .ok_or_else(|| RepoError::NotFound(name.to_string()))
    }

    /// The repo whose main checkout is at `root`, if one is registered.
    pub async fn find_by_path(db: &Database, root: &Path) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {COLUMNS} FROM repos WHERE path = ?"))
            .bind(root.to_string_lossy().as_ref())
            .fetch_optional(&**db)
            .await
    }

    /// Every repo, by name.
    pub async fn list(db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {COLUMNS} FROM repos ORDER BY name"))
            .fetch_all(&**db)
            .await
    }

    /// Forget the repo. Nothing on disk is touched. Refused while nit
    /// tracks worktrees in it: they live inside it.
    pub async fn remove(db: &Database, name: &str) -> Result<Self, RepoError> {
        let repo = Self::find(db, name).await?;
        let workers: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM worktrees WHERE repo_id = ?")
            .bind(repo.id)
            .fetch_one(&**db)
            .await?;
        if workers > 0 {
            return Err(RepoError::InUse {
                name: name.to_string(),
                workers,
            });
        }
        sqlx::query("DELETE FROM repos WHERE id = ?")
            .bind(repo.id)
            .execute(&**db)
            .await?;
        Ok(repo)
    }
}

const NAME_MAX: usize = 40;

/// Lowercase letters and digits, in groups joined by single dashes.
fn is_slug(raw: &str) -> bool {
    raw.len() <= NAME_MAX
        && raw.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_repo_name_is_lowercase_words_joined_by_single_dashes() {
        for good in ["zim", "side-project", "app2", "a-b-c"] {
            assert!(is_slug(good), "{good}");
        }
        for bad in ["", "Zim", "two words", "-x", "x-", "a--b", "a/b", "ünï"] {
            assert!(!is_slug(bad), "{bad}");
        }
        assert!(!is_slug(&"x".repeat(NAME_MAX + 1)));
    }
}
