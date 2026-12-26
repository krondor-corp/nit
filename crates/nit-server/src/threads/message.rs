//! [`Message`] — something said in a thread.

use chrono::{DateTime, Utc};
use sqlx::SqliteExecutor;
use uuid::Uuid;

use nit_api::threads::Author;
use nit_core::names::CommitId;

use super::thread::Anchor;
use crate::database::{Database, DbText, DbUuid};

const COLUMNS: &str = "id, author, author_name, external_id, body, snapshot, path, line_start, \
                       line_end, quote, created_at";

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Message {
    id: DbUuid,
    author: DbText<Author>,
    author_name: Option<String>,
    external_id: Option<String>,
    body: String,
    snapshot: Option<String>,
    path: Option<String>,
    line_start: Option<i64>,
    line_end: Option<i64>,
    quote: Option<String>,
    created_at: DateTime<Utc>,
}

/// Who says a message, what, and where the worktree was.
pub struct Said<'a> {
    pub author: Author,
    /// Who, when that isn't the kind: a GitHub login, a name in Linear.
    pub author_name: Option<&'a str>,
    /// Its id where it was written, or mirrored to.
    pub external_id: Option<&'a str>,
    pub body: &'a str,
    /// The worktree when it was said: what changed between two messages
    /// is the diff between their snapshots. None when it couldn't be
    /// taken, or there is no worktree.
    pub snapshot: Option<&'a CommitId>,
    /// The lines it is about, quoted, if it quotes any.
    pub on: Option<&'a Anchor>,
}

impl<'a> Said<'a> {
    /// `body` by `author`, nowhere in particular.
    pub fn just(author: Author, body: &'a str) -> Self {
        Self {
            author,
            author_name: None,
            external_id: None,
            body,
            snapshot: None,
            on: None,
        }
    }
}

impl Message {
    pub fn id(&self) -> Uuid {
        self.id.into()
    }

    pub fn author(&self) -> Author {
        *self.author
    }

    /// Where it was written, or mirrored to: a GitHub or Linear
    /// comment's id.
    pub fn external_id(&self) -> Option<&str> {
        self.external_id.as_deref()
    }

    pub fn author_name(&self) -> Option<&str> {
        self.author_name.as_deref()
    }

    pub fn body(&self) -> &str {
        &self.body
    }

    pub fn snapshot(&self) -> Option<&str> {
        self.snapshot.as_deref()
    }

    /// The file it quotes from.
    pub fn path(&self) -> Option<&str> {
        self.path.as_deref()
    }

    /// The lines it quotes, first and last.
    pub fn lines(&self) -> Option<(u32, u32)> {
        let line = |n: i64| u32::try_from(n).ok();
        Some((line(self.line_start?)?, line(self.line_end?)?))
    }

    pub fn quote(&self) -> Option<&str> {
        self.quote.as_deref()
    }

    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }

    /// Add a message to `thread`, in the transaction (or not) `exec` is:
    /// its id.
    pub async fn create<'e>(
        thread: Uuid,
        said: &Said<'_>,
        exec: impl SqliteExecutor<'e>,
    ) -> Result<Uuid, sqlx::Error> {
        let id = DbUuid::new();
        let (path, start, end, quote) = match said.on {
            Some(Anchor::Lines {
                path,
                start,
                end,
                quote,
                ..
            }) => (
                Some(path.as_str()),
                Some(i64::from(*start)),
                Some(i64::from(*end)),
                Some(quote.as_str()),
            ),
            Some(Anchor::File { path }) => (Some(path.as_str()), None, None, None),
            Some(Anchor::Worker) | None => (None, None, None, None),
        };
        sqlx::query(&format!(
            "INSERT INTO messages (thread_id, {COLUMNS}) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
        ))
        .bind(DbUuid::from(thread))
        .bind(id)
        .bind(said.author.as_str())
        .bind(said.author_name)
        .bind(said.external_id)
        .bind(said.body)
        .bind(said.snapshot.map(CommitId::as_str))
        .bind(path)
        .bind(start)
        .bind(end)
        .bind(quote)
        .bind(Utc::now())
        .execute(exec)
        .await?;
        Ok(id.into())
    }

    pub async fn by_id(id: Uuid, db: &Database) -> Result<Option<Self>, sqlx::Error> {
        sqlx::query_as(&format!("SELECT {COLUMNS} FROM messages WHERE id = ?"))
            .bind(DbUuid::from(id))
            .fetch_optional(&**db)
            .await
    }

    /// Whether a message with this id where it was written is here: one
    /// read in already, or one of nit's own mirrored there.
    pub async fn has_external(external_id: &str, db: &Database) -> Result<bool, sqlx::Error> {
        let count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM messages WHERE external_id = ?")
            .bind(external_id)
            .fetch_one(&**db)
            .await?;
        Ok(count > 0)
    }

    /// Record where it was mirrored to, once it has been.
    pub async fn mirrored(&mut self, external_id: &str, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE messages SET external_id = ? WHERE id = ?")
            .bind(external_id)
            .bind(self.id)
            .execute(&**db)
            .await?;
        self.external_id = Some(external_id.to_string());
        Ok(())
    }

    /// Everything said in `thread`, in order.
    pub async fn ls_by_thread(thread: Uuid, db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(&format!(
            "SELECT {COLUMNS} FROM messages WHERE thread_id = ? ORDER BY created_at, rowid"
        ))
        .bind(DbUuid::from(thread))
        .fetch_all(&**db)
        .await
    }
}
