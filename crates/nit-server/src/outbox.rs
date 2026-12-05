//! [`Outbox`] — what nit is to post to GitHub for the agent: a reply in a
//! review thread, resolving one. One row per action, written in the same
//! transaction as the agent's message, so nothing said is lost and
//! nothing is found twice.
//!
//! The [`SendOutbox`](crate::tasks::SendOutbox) job sends it: it claims
//! one row at a time (pending to sending, one winner, never a row of a
//! thread with one already in flight), posts it, and marks it sent. So
//! each action is posted once, and a thread's in the order they were
//! written. A post that fails goes back to pending, to be tried again,
//! and after [`MOST_TRIES`] is failed, with why: said in its thread, and
//! the thread's later actions wait behind it (a thread is not resolved
//! without the reply that says why). A post that could not be tried at
//! all (no GitHub login, GitHub unreachable) is not a try.
//!
//! NOTE(canonical): everything nit posts to GitHub goes through here.

use std::fmt;
use std::str::FromStr;

use chrono::Utc;
use sqlx::SqliteExecutor;
use uuid::Uuid;

use crate::database::{Database, DbText, DbUuid};

/// How many times a post is tried before it is failed.
pub const MOST_TRIES: i64 = 5;

/// What a row posts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The message, as a reply in its thread's review thread.
    Reply,
    /// The review thread resolved.
    Resolve,
}

impl Kind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Kind::Reply => "reply",
            Kind::Resolve => "resolve",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not one of `reply`, `resolve`")]
pub struct KindParseError(String);

impl FromStr for Kind {
    type Err = KindParseError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        match raw {
            "reply" => Ok(Kind::Reply),
            "resolve" => Ok(Kind::Resolve),
            other => Err(KindParseError(other.to_string())),
        }
    }
}

/// Where a row is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Pending,
    /// Claimed by a sender.
    Sending,
    Sent,
    /// Out of tries.
    Failed,
}

impl State {
    pub const fn as_str(self) -> &'static str {
        match self {
            State::Pending => "pending",
            State::Sending => "sending",
            State::Sent => "sent",
            State::Failed => "failed",
        }
    }
}

/// A row claimed to be sent.
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Entry {
    id: i64,
    thread_id: DbUuid,
    message_id: Option<DbUuid>,
    kind: DbText<Kind>,
    attempts: i64,
}

impl Entry {
    pub fn thread(&self) -> Uuid {
        self.thread_id.into()
    }

    pub fn message(&self) -> Option<Uuid> {
        self.message_id.map(Into::into)
    }

    pub fn kind(&self) -> Kind {
        *self.kind
    }
}

pub struct Outbox;

impl Outbox {
    /// Add an action, in the transaction (or not) `exec` is.
    pub async fn add<'e>(
        thread: Uuid,
        message: Option<Uuid>,
        kind: Kind,
        exec: impl SqliteExecutor<'e>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO outbox (thread_id, message_id, kind, created_at) VALUES (?, ?, ?, ?)",
        )
        .bind(DbUuid::from(thread))
        .bind(message.map(DbUuid::from))
        .bind(kind.as_str())
        .bind(Utc::now())
        .execute(exec)
        .await?;
        Ok(())
    }

    /// The oldest pending action of a thread with none in flight and
    /// none failed, now claimed: no other sender will have it.
    pub async fn claim(db: &Database) -> Result<Option<Entry>, sqlx::Error> {
        sqlx::query_as(
            "UPDATE outbox SET state = ?1, attempts = attempts + 1 \
             WHERE id = ( \
               SELECT id FROM outbox WHERE state = ?2 \
               AND thread_id NOT IN \
                 (SELECT thread_id FROM outbox WHERE state IN (?1, ?3)) \
               ORDER BY id LIMIT 1 \
             ) AND state = ?2 \
             RETURNING id, thread_id, message_id, kind, attempts",
        )
        .bind(State::Sending.as_str())
        .bind(State::Pending.as_str())
        .bind(State::Failed.as_str())
        .fetch_optional(&**db)
        .await
    }

    pub async fn sent(entry: &Entry, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE outbox SET state = ?, error = NULL, sent_at = ? WHERE id = ?")
            .bind(State::Sent.as_str())
            .bind(Utc::now())
            .bind(entry.id)
            .execute(&**db)
            .await?;
        Ok(())
    }

    /// It could not be posted: tried again later, or, out of tries,
    /// failed. Whether it is failed.
    pub async fn not_sent(entry: &Entry, error: &str, db: &Database) -> Result<bool, sqlx::Error> {
        let failed = entry.attempts >= MOST_TRIES;
        let state = match failed {
            true => State::Failed,
            false => State::Pending,
        };
        sqlx::query("UPDATE outbox SET state = ?, error = ? WHERE id = ?")
            .bind(state.as_str())
            .bind(error)
            .bind(entry.id)
            .execute(&**db)
            .await?;
        Ok(failed)
    }

    /// It could not be tried (no GitHub login, GitHub unreachable):
    /// pending again, and not a try.
    pub async fn release(entry: &Entry, error: &str, db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE outbox SET state = ?, attempts = attempts - 1, error = ? WHERE id = ?")
            .bind(State::Pending.as_str())
            .bind(error)
            .bind(entry.id)
            .execute(&**db)
            .await?;
        Ok(())
    }

    /// Rows left `sending` by a daemon that stopped mid-post: pending
    /// again. (A post that reached GitHub before the stop is posted again;
    /// a stop is rarer than a race.)
    pub async fn recover(db: &Database) -> Result<(), sqlx::Error> {
        sqlx::query("UPDATE outbox SET state = ? WHERE state = ?")
            .bind(State::Pending.as_str())
            .bind(State::Sending.as_str())
            .execute(&**db)
            .await?;
        Ok(())
    }

    /// Everything waiting, as `(thread, kind, state, error)`: for tests.
    pub async fn ls(
        db: &Database,
    ) -> Result<Vec<(String, String, String, Option<String>)>, sqlx::Error> {
        sqlx::query_as("SELECT thread_id, kind, state, error FROM outbox ORDER BY id")
            .fetch_all(&**db)
            .await
    }
}
