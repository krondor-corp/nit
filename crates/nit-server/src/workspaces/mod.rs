//! Workspaces: what owns everything.
//!
//! A workspace is where a set of connections lives (a Linear account, a
//! GitHub account or org) with the profiles and repos that use them. A
//! key acts in exactly one. Putting the column on every table from the
//! start is far cheaper than adding it later.
//!
//! A workspace separates *data*. It does not isolate *execution*: workers
//! from every workspace run as the same user on the server's machine. See
//! ROADMAP.md.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use crate::db::Database;

const COLUMNS: &str = "id, slug, name, created_at";
const SLUG_MAX: usize = 40;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Workspace {
    id: Uuid,
    slug: String,
    name: String,
    created_at: DateTime<Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum WorkspaceError {
    #[error(
        "`{0}` is not a workspace slug: use lowercase letters, digits and single dashes \
         (at most {SLUG_MAX} characters)"
    )]
    InvalidSlug(String),
    #[error("there is already a workspace `{0}`")]
    Taken(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

impl Workspace {
    pub fn id(&self) -> Uuid {
        self.id
    }

    /// The workspace's short, unique name: what keys and commands refer
    /// to it by.
    pub fn slug(&self) -> &str {
        &self.slug
    }

    /// What a person calls it. The slug, unless one was given.
    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn created_at(&self) -> &DateTime<Utc> {
        &self.created_at
    }

    pub async fn find_by_id(id: Uuid, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {COLUMNS} FROM workspaces WHERE id = ?"))
            .bind(id)
            .fetch_optional(&**db)
            .await
    }

    pub async fn find_by_slug(slug: &str, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {COLUMNS} FROM workspaces WHERE slug = ?"))
            .bind(slug)
            .fetch_optional(&**db)
            .await
    }

    /// Every workspace, oldest first.
    pub async fn list(db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM workspaces ORDER BY created_at, slug"
        ))
        .fetch_all(&**db)
        .await
    }

    /// Create the workspace `slug`. A slug that is malformed or taken is
    /// refused, never adjusted: the operator typed it and will type it
    /// again.
    pub async fn create(
        slug: &str,
        name: Option<&str>,
        db: &Database,
    ) -> Result<Self, WorkspaceError> {
        if !is_slug(slug) {
            return Err(WorkspaceError::InvalidSlug(slug.to_string()));
        }
        let mut tx = db.begin().await?;
        let taken: Option<i64> = sqlx::query_scalar("SELECT 1 FROM workspaces WHERE slug = ?")
            .bind(slug)
            .fetch_optional(&mut *tx)
            .await?;
        if taken.is_some() {
            return Err(WorkspaceError::Taken(slug.to_string()));
        }
        let workspace = sqlx::query_as(&format!(
            "INSERT INTO workspaces (id, slug, name, created_at) VALUES (?, ?, ?, ?) \
             RETURNING {COLUMNS}"
        ))
        .bind(Uuid::new_v4())
        .bind(slug)
        .bind(name.unwrap_or(slug))
        .bind(Utc::now())
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(workspace)
    }
}

/// Lowercase letters and digits, in groups joined by single dashes.
pub(crate) fn is_slug(raw: &str) -> bool {
    raw.len() <= SLUG_MAX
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
    fn a_slug_is_lowercase_words_joined_by_single_dashes() {
        for good in ["krondor", "side-project", "team2", "a-b-c"] {
            assert!(is_slug(good), "{good}");
        }
        for bad in ["", "Krondor", "two words", "-x", "x-", "a--b", "a/b", "ünï"] {
            assert!(!is_slug(bad), "{bad}");
        }
        assert!(!is_slug(&"x".repeat(SLUG_MAX + 1)));
    }

    #[tokio::test]
    async fn a_workspace_is_named_for_its_slug_unless_told_otherwise() {
        let db = Database::in_memory().await.unwrap();
        let plain = Workspace::create("krondor", None, &db).await.unwrap();
        assert_eq!((plain.slug(), plain.name()), ("krondor", "krondor"));
        let named = Workspace::create("side", Some("Side projects"), &db)
            .await
            .unwrap();
        assert_eq!(named.name(), "Side projects");

        let found = Workspace::find_by_slug("side", &db).await.unwrap().unwrap();
        assert_eq!(found.id(), named.id());
        let all = Workspace::list(&db).await.unwrap();
        assert_eq!(all.len(), 2);
    }

    #[tokio::test]
    async fn a_taken_or_malformed_slug_is_refused_not_adjusted() {
        let db = Database::in_memory().await.unwrap();
        Workspace::create("krondor", None, &db).await.unwrap();
        assert!(matches!(
            Workspace::create("krondor", None, &db).await,
            Err(WorkspaceError::Taken(_))
        ));
        assert!(matches!(
            Workspace::create("Krondor Corp", None, &db).await,
            Err(WorkspaceError::InvalidSlug(_))
        ));
        assert_eq!(Workspace::list(&db).await.unwrap().len(), 1);
    }
}
