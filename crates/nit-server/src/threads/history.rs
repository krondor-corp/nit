//! [`Event`] — a change of a thread's state: who made it, from what, to
//! what, when, and the message it came with. A thread's events are its
//! history, and its state is what they reduce to ([`reduce`]): every
//! change is recorded in the same transaction as the state it sets.
//!
//! NOTE(canonical): a thread's state changes only through
//! `Thread::transition` (or a transaction that calls [`Event::record`]):
//! nothing writes `threads.state` without an event.

use chrono::{DateTime, Utc};
use sqlx::SqliteExecutor;
use uuid::Uuid;

use nit_api::threads::{Author, ThreadState};

use crate::database::{Database, DbText, DbUuid};

#[derive(Debug, Clone, sqlx::FromRow)]
pub struct Event {
    from_state: Option<DbText<ThreadState>>,
    to_state: DbText<ThreadState>,
    actor: DbText<Author>,
    actor_name: Option<String>,
    message_id: Option<DbUuid>,
    at: DateTime<Utc>,
}

/// Who made a change: you, the agent, nit, or someone on GitHub or Linear.
#[derive(Debug, Clone, Copy)]
pub struct Actor<'a> {
    pub kind: Author,
    /// Who, when that isn't the kind: a GitHub login, a name in Linear.
    pub name: Option<&'a str>,
}

impl Actor<'_> {
    pub const NIT: Actor<'static> = Actor {
        kind: Author::Nit,
        name: None,
    };

    pub const fn just(kind: Author) -> Self {
        Self { kind, name: None }
    }
}

impl Event {
    pub fn from(&self) -> Option<ThreadState> {
        self.from_state.as_deref().copied()
    }

    pub fn to(&self) -> ThreadState {
        *self.to_state
    }

    pub fn actor(&self) -> Author {
        *self.actor
    }

    pub fn actor_name(&self) -> Option<&str> {
        self.actor_name.as_deref()
    }

    pub fn message(&self) -> Option<Uuid> {
        self.message_id.map(Into::into)
    }

    pub fn at(&self) -> DateTime<Utc> {
        self.at
    }

    /// Record a change of `thread`'s state, in the transaction `exec` is
    /// (the one that sets it).
    pub async fn record<'e>(
        thread: Uuid,
        from: Option<ThreadState>,
        to: ThreadState,
        by: Actor<'_>,
        message: Option<Uuid>,
        exec: impl SqliteExecutor<'e>,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO thread_events \
             (thread_id, from_state, to_state, actor, actor_name, message_id, at) \
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(DbUuid::from(thread))
        .bind(from.map(ThreadState::as_str))
        .bind(to.as_str())
        .bind(by.kind.as_str())
        .bind(by.name)
        .bind(message.map(DbUuid::from))
        .bind(Utc::now())
        .execute(exec)
        .await?;
        Ok(())
    }

    /// `thread`'s history, oldest first.
    pub async fn ls(thread: Uuid, db: &Database) -> Result<Vec<Self>, sqlx::Error> {
        sqlx::query_as(
            "SELECT from_state, to_state, actor, actor_name, message_id, at \
             FROM thread_events WHERE thread_id = ? ORDER BY id",
        )
        .bind(DbUuid::from(thread))
        .fetch_all(&**db)
        .await
    }
}

/// The state a history reduces to: the last change's, if each change
/// starts where the one before it ended. `None` for a history that
/// doesn't chain (or is empty): one that can't be trusted.
pub fn reduce(history: &[(Option<ThreadState>, ThreadState)]) -> Option<ThreadState> {
    let mut state = None;
    for (from, to) in history {
        if *from != state {
            return None;
        }
        state = Some(*to);
    }
    state
}

#[cfg(test)]
mod tests {
    use super::*;
    use ThreadState::*;

    #[test]
    fn a_history_reduces_to_its_last_state_only_if_it_chains() {
        let chained = [
            (None, Pending),
            (Some(Pending), Delivered),
            (Some(Delivered), Resolved),
            (Some(Resolved), Pending),
        ];
        assert_eq!(reduce(&chained), Some(Pending));
        let broken = [(None, Pending), (Some(Delivered), Answered)];
        assert_eq!(reduce(&broken), None);
        assert_eq!(reduce(&[]), None);
    }
}
