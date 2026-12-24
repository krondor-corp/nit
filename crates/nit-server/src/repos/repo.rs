//! [`Repo`] — a place nit works in, and its queries: a registered
//! checkout, or a profile's home, where its standing worker sits, and
//! any on work that belongs to no repo. A home
//! is known beside the repos, by its profile's name, and is no checkout:
//! nothing of git's is asked of it.

use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use uuid::Uuid;

use nit_core::names::{ProfileName, RepoName};

use crate::database::{Database, DbText, DbUuid};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Repo {
    id: DbUuid,
    name: DbText<RepoName>,
    path: String,
    /// The profile whose home it is; `None` for a checkout.
    home_of: Option<DbText<ProfileName>>,
    created_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum RepoError {
    #[error("there is already a repo `{0}`")]
    NameTaken(RepoName),
    #[error("{path} is already registered, as `{name}`")]
    PathTaken { path: String, name: RepoName },
    #[error(
        "repos.{name}: the config says its checkout is at {declared}, but nit has `{name}` at \
         {registered}: give that path, or have nit forget it first by taking its entry out of the \
         config"
    )]
    Elsewhere {
        name: RepoName,
        declared: String,
        registered: String,
    },
    #[error(
        "`{0}` is a profile's home, where its workers sit, and not a checkout: there are no \
         branches, worktrees or diffs in it"
    )]
    Home(RepoName),
    #[error("no repo `{0}`: see `nit repo ls`")]
    NotFound(RepoName),
    #[error("nit tracks {worktrees} worktree(s) in `{name}`: remove them first (`nit wt ls --repo {name}`)")]
    InUse { name: RepoName, worktrees: i64 },
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

impl Repo {
    pub fn id(&self) -> Uuid {
        self.id.into()
    }

    pub fn name(&self) -> &RepoName {
        &self.name
    }

    /// The main checkout's directory.
    pub fn path(&self) -> &Path {
        Path::new(&self.path)
    }

    pub fn created_at(&self) -> &DateTime<Utc> {
        &self.created_at
    }

    /// The profile whose home it is; `None` for a checkout.
    pub fn home_of(&self) -> Option<&ProfileName> {
        self.home_of.as_deref()
    }

    /// It, as a checkout: refused for a profile's home, which is none.
    pub fn checkout(self) -> Result<Self, RepoError> {
        match self.home_of {
            Some(_) => Err(RepoError::Home(self.name.into_inner())),
            None => Ok(self),
        }
    }

    /// Know the directory at `path` as `profile`'s home, called `place`.
    /// A home already known there is the same one; one known at another
    /// path is refused, naming both, as a repo declared elsewhere is.
    pub async fn house(
        place: &RepoName,
        profile: &ProfileName,
        path: &Path,
        db: &Database,
    ) -> Result<Self, RepoError> {
        let known = Self::declare(place, path, db).await?;
        if known.home_of() == Some(profile) {
            return Ok(known);
        }
        Ok(
            sqlx::query_as("UPDATE repos SET home_of = ? WHERE id = ? RETURNING *")
                .bind(DbText::from(profile.clone()))
                .bind(known.id)
                .fetch_one(&**db)
                .await?,
        )
    }

    /// Register the checkout at `root` as `name`. `root` is taken as
    /// given: the caller has already found the checkout's root.
    pub async fn create(name: &RepoName, root: &Path, db: &Database) -> Result<Self, RepoError> {
        if Self::find_by_name(name, db).await?.is_some() {
            return Err(RepoError::NameTaken(name.clone()));
        }
        if let Some(there) = Self::find_by_path(root, db).await? {
            return Err(RepoError::PathTaken {
                path: root.display().to_string(),
                name: there.name().clone(),
            });
        }
        Ok(sqlx::query_as(
            r#"
            INSERT INTO repos (id, name, path, created_at)
            VALUES (?, ?, ?, ?)
            RETURNING *
            "#,
        )
        .bind(DbUuid::new())
        .bind(DbText::from(name.clone()))
        .bind(root.to_string_lossy().as_ref())
        .bind(Utc::now())
        .fetch_one(&**db)
        .await?)
    }

    /// Register the checkout at `root` as `name`, which the config
    /// declares there. A repo already registered as `name` at `root` is
    /// the same one; one at another path is refused, naming both.
    pub async fn declare(name: &RepoName, root: &Path, db: &Database) -> Result<Self, RepoError> {
        match Self::find_by_name(name, db).await? {
            Some(there) if same_place(there.path(), root) => Ok(there),
            Some(there) => Err(RepoError::Elsewhere {
                name: name.clone(),
                declared: root.display().to_string(),
                registered: there.path.clone(),
            }),
            None => Self::create(name, root, db).await,
        }
    }

    pub async fn find_by_name(name: &RepoName, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM repos WHERE name = ?")
            .bind(name.as_str())
            .fetch_optional(&**db)
            .await
    }

    /// The repo whose main checkout is at `root`.
    pub async fn find_by_path(root: &Path, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM repos WHERE path = ?")
            .bind(root.to_string_lossy().as_ref())
            .fetch_optional(&**db)
            .await
    }

    /// The home `dir` is in: the innermost, if one is in another.
    /// `dir` is a real path; a home is compared by its own.
    pub async fn home_around(dir: &Path, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        let homes: Vec<Self> = sqlx::query_as("SELECT * FROM repos WHERE home_of IS NOT NULL")
            .fetch_all(&**db)
            .await?;
        Ok(homes
            .into_iter()
            .filter(|home| dir.starts_with(home.real_path()))
            .max_by_key(|home| home.real_path().components().count()))
    }

    /// Its directory, with no link in it, where it can be read.
    pub fn real_path(&self) -> PathBuf {
        fs::canonicalize(self.path()).unwrap_or_else(|_| self.path().to_path_buf())
    }

    /// The repo called `name`, which must be there.
    pub async fn named(name: &RepoName, db: &Database) -> Result<Self, RepoError> {
        Self::find_by_name(name, db)
            .await?
            .ok_or_else(|| RepoError::NotFound(name.clone()))
    }

    /// The checkout called `name`, which must be there, and no profile's
    /// home: what anything that asks git takes.
    pub async fn checkout_named(name: &RepoName, db: &Database) -> Result<Self, RepoError> {
        Self::named(name, db).await?.checkout()
    }

    /// Every repo, by name.
    pub async fn ls(db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as("SELECT * FROM repos ORDER BY name")
            .fetch_all(&**db)
            .await
    }

    /// Forget the repo. Nothing on disk is touched. Refused while nit
    /// tracks worktrees in it: they live inside it.
    pub async fn delete(self, db: &Database) -> Result<(), RepoError> {
        let worktrees: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM worktrees WHERE repo_id = ?")
            .bind(self.id)
            .fetch_one(&**db)
            .await?;
        if worktrees > 0 {
            return Err(RepoError::InUse {
                name: self.name.into_inner(),
                worktrees,
            });
        }
        sqlx::query("DELETE FROM repos WHERE id = ?")
            .bind(self.id)
            .execute(&**db)
            .await?;
        Ok(())
    }
}

/// Whether two paths are one directory, however each is spelled: the
/// config's may go through a link that git's does not.
pub fn same_place(a: &Path, b: &Path) -> bool {
    a == b
        || matches!(
            (fs::canonicalize(a), fs::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(raw: &str) -> RepoName {
        RepoName::parse(raw).unwrap()
    }

    #[tokio::test]
    async fn a_checkout_is_registered_once_under_one_name() {
        let dir = tempfile::tempdir().unwrap();
        let db = Database::open(&dir.path().join("nit.db")).await.unwrap();
        let zim = Repo::create(&name("zim"), Path::new("/code/zim"), &db)
            .await
            .unwrap();
        assert_eq!(zim.name().as_str(), "zim");
        assert_eq!(zim.path(), Path::new("/code/zim"));

        let again = Repo::create(&name("zim"), Path::new("/code/other"), &db).await;
        assert!(matches!(again, Err(RepoError::NameTaken(_))));
        let twice = Repo::create(&name("zim2"), Path::new("/code/zim"), &db).await;
        assert!(matches!(twice, Err(RepoError::PathTaken { .. })));

        let listed = Repo::ls(&db).await.unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].id(), zim.id());
        let missing = Repo::named(&name("nope"), &db).await;
        assert!(matches!(missing, Err(RepoError::NotFound(_))));

        zim.delete(&db).await.unwrap();
        assert!(Repo::ls(&db).await.unwrap().is_empty());
    }
}
