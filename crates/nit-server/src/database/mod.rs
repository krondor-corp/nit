//! The database: the connection every model's queries take, and how a
//! model's fields are typed in it.
//!
//! * [`Database`] is the pool. Queries are associated functions on the
//!   model they read or write, and take `db: &Database` last.
//! * [`types`] are the column types: [`DbUuid`] for ids, and
//!   [`DbText`] for any value with a text form (a name, a branch, a
//!   state), so a model holds the checked type, not a `String`.
//!
//! * [`Changes`] travels with it: a model says what it wrote there, once
//!   it is committed, for `GET /events`.
//!
//! Models live with their subject (`repos`, `worktrees`, `linear`), not
//! here. The schema is `migrations/`, run when a database is opened.

mod sqlite;
pub mod types;

use std::ops::Deref;
use std::path::Path;

use sqlx::{Sqlite, SqlitePool, Transaction};

use crate::changes::Changes;

pub use sqlite::DatabaseSetupError;
pub use types::{DbText, DbUuid};

/// A connected, migrated SQLite pool, and where what is written to it is
/// said. Derefs to [`SqlitePool`], so a query runs on `&**db`.
#[derive(Clone, Debug)]
pub struct Database {
    pool: SqlitePool,
    changes: Changes,
}

impl Database {
    /// Open the database file at `path`, making it and its directory if
    /// they aren't there, and bring its schema up to date.
    pub async fn open(path: &Path) -> Result<Self, DatabaseSetupError> {
        Ok(Self {
            pool: sqlite::open(path).await?,
            changes: Changes::default(),
        })
    }

    /// Where a model says what it has written.
    pub fn changes(&self) -> &Changes {
        &self.changes
    }

    /// Begin a transaction that reads and then writes on what it read.
    ///
    /// NOTE(canonical): use this, not `begin()`, wherever a transaction
    /// reads before it writes. It takes the write lock at once (`BEGIN
    /// IMMEDIATE`), waiting its turn; a plain `BEGIN` that reads, and
    /// then finds another connection has written, fails at its first
    /// write with "database is locked" however long it would wait.
    pub async fn begin_write(&self) -> Result<Transaction<'static, Sqlite>, sqlx::Error> {
        self.pool.begin_with("BEGIN IMMEDIATE").await
    }
}

impl Deref for Database {
    type Target = SqlitePool;

    fn deref(&self) -> &Self::Target {
        &self.pool
    }
}
