//! [`Message`] — something said in a thread.

use chrono::{DateTime, Utc};
use uuid::Uuid;

use nit_api::threads::Author;

use crate::database::{Database, DbText, DbUuid};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Message {
    author: DbText<Author>,
    body: String,
    created_at: DateTime<Utc>,
}

impl Message {
    pub fn author(&self) -> Author {
        *self.author
    }

    pub fn body(&self) -> &str {
        &self.body
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    /// Add a message to `thread`.
    pub async fn create(
        thread: Uuid,
        author: Author,
        body: &str,
        db: &Database,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO messages (id, thread_id, author, body, created_at) VALUES (?, ?, ?, ?, ?)",
        )
        .bind(DbUuid::new())
        .bind(DbUuid::from(thread))
        .bind(author.as_str())
        .bind(body)
        .bind(Utc::now())
        .execute(&**db)
        .await?;
        Ok(())
    }

    /// Everything said in `thread`, in order.
    pub async fn ls_by_thread(thread: Uuid, db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT author, body, created_at FROM messages WHERE thread_id = ? \
             ORDER BY created_at, rowid",
        )
        .bind(DbUuid::from(thread))
        .fetch_all(&**db)
        .await
    }
}
