//! [`Review`] — a set of threads for one worker, held while written and
//! delivered together.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use nit_api::events::Change;
use nit_api::reviews::ReviewState;
use nit_core::names::{Branch, RepoName};

use crate::database::{Database, DbText, DbUuid};
use crate::worktrees::Worktree;

const SELECT: &str = r#"
    SELECT v.id, v.worktree_id, r.name AS repo, w.branch, v.state, v.created_at, v.sent_at
    FROM reviews v
    JOIN worktrees w ON w.id = v.worktree_id
    JOIN repos r ON r.id = w.repo_id
"#;

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Review {
    id: DbUuid,
    worktree_id: DbUuid,
    repo: DbText<RepoName>,
    branch: DbText<Branch>,
    state: DbText<ReviewState>,
    created_at: DateTime<Utc>,
    sent_at: Option<DateTime<Utc>>,
}

#[derive(Debug, thiserror::Error)]
pub enum ReviewError {
    #[error("no such review")]
    NotFound(Uuid),
    #[error("the review was sent already")]
    Sent(Uuid),
    #[error("the review has nothing in it yet: comment first, or leave it open")]
    Empty(Uuid),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

impl Review {
    pub fn id(&self) -> Uuid {
        self.id.into()
    }

    pub fn worktree(&self) -> Uuid {
        self.worktree_id.into()
    }

    pub fn repo(&self) -> &RepoName {
        &self.repo
    }

    pub fn branch(&self) -> &Branch {
        &self.branch
    }

    pub fn state(&self) -> ReviewState {
        *self.state
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    pub fn sent_at(&self) -> Option<DateTime<Utc>> {
        self.sent_at
    }

    /// The worker's open review: the one it has, or a new one.
    pub async fn open_for(worktree: &Worktree, db: &Database) -> Result<Self, sqlx::Error> {
        if let Some(open) = Self::find_open(worktree.id(), db).await? {
            return Ok(open);
        }
        let id = DbUuid::new();
        let inserted = sqlx::query(
            "INSERT INTO reviews (id, worktree_id, state, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(id)
        .bind(DbUuid::from(worktree.id()))
        .bind(ReviewState::Open.as_str())
        .bind(Utc::now())
        .execute(&**db)
        .await;
        match inserted {
            Ok(_) => {
                let review = Self::by_id(id, db).await?;
                review.say_changed(db);
                Ok(review)
            }
            // Another start got there first: that one is the open review.
            Err(sqlx::Error::Database(e)) if e.is_unique_violation() => {
                Self::find_open(worktree.id(), db)
                    .await?
                    .ok_or(sqlx::Error::RowNotFound)
            }
            Err(e) => Err(e),
        }
    }

    pub async fn find_open(worktree: Uuid, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("{SELECT} WHERE v.worktree_id = ? AND v.state = ?"))
            .bind(DbUuid::from(worktree))
            .bind(ReviewState::Open.as_str())
            .fetch_optional(&**db)
            .await
    }

    /// A worker's reviews, the newest first.
    pub async fn ls_for(worktree: Uuid, db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "{SELECT} WHERE v.worktree_id = ? ORDER BY v.created_at DESC, v.rowid DESC"
        ))
        .bind(DbUuid::from(worktree))
        .fetch_all(&**db)
        .await
    }

    /// The review `id`, which must be there.
    pub async fn named(id: Uuid, db: &Database) -> Result<Self, ReviewError> {
        sqlx::query_as(&format!("{SELECT} WHERE v.id = ?"))
            .bind(DbUuid::from(id))
            .fetch_optional(&**db)
            .await?
            .ok_or(ReviewError::NotFound(id))
    }

    async fn by_id(id: DbUuid, db: &Database) -> Result<Self, sqlx::Error> {
        sqlx::query_as(&format!("{SELECT} WHERE v.id = ?"))
            .bind(id)
            .fetch_one(&**db)
            .await
    }

    /// Its threads' ids, in the order they were written.
    pub async fn threads(&self, db: &Database) -> Result<Vec<Uuid>, sqlx::Error> {
        let ids: Vec<(DbUuid,)> =
            sqlx::query_as("SELECT id FROM threads WHERE review_id = ? ORDER BY created_at, rowid")
                .bind(self.id)
                .fetch_all(&**db)
                .await?;
        Ok(ids.into_iter().map(|(id,)| id.into()).collect())
    }

    /// Throw it away, with the threads held in it (their messages and
    /// history go with them): none of them was given to the agent. How
    /// many threads went.
    pub async fn discard(self, db: &Database) -> Result<usize, ReviewError> {
        if self.state() == ReviewState::Sent {
            return Err(ReviewError::Sent(self.id()));
        }
        let mut tx = db.begin_write().await?;
        let gone = sqlx::query("DELETE FROM threads WHERE review_id = ?")
            .bind(self.id)
            .execute(&mut *tx)
            .await?;
        sqlx::query("DELETE FROM reviews WHERE id = ?")
            .bind(self.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.say_changed(db);
        Ok(gone.rows_affected() as usize)
    }

    /// Send it: its threads may now be delivered.
    pub async fn send(&mut self, db: &Database) -> Result<(), ReviewError> {
        if self.state() == ReviewState::Sent {
            return Err(ReviewError::Sent(self.id()));
        }
        if self.threads(db).await?.is_empty() {
            return Err(ReviewError::Empty(self.id()));
        }
        sqlx::query("UPDATE reviews SET state = ?, sent_at = ? WHERE id = ?")
            .bind(ReviewState::Sent.as_str())
            .bind(Utc::now())
            .bind(self.id)
            .execute(&**db)
            .await?;
        *self = Self::by_id(self.id, db).await?;
        self.say_changed(db);
        Ok(())
    }

    /// Say its worker changed: a review is part of what a worker shows.
    fn say_changed(&self, db: &Database) {
        db.changes().say(Change::Worker {
            worker: self.worktree().to_string(),
            repo: self.repo.to_string(),
            branch: self.branch.to_string(),
        });
    }
}
