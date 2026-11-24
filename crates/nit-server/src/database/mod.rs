//! The database: the connection every model's queries take, and how a
//! model's fields are typed in it.
//!
//! * [`Database`] is the pool. Queries are associated functions on the
//!   model they read or write, and take `db: &Database` last.
//! * [`types`] are the column types: [`DbUuid`] for ids, and
//!   [`DbText`] for any value with a text form (a name, a branch, a
//!   state), so a model holds the checked type, not a `String`.
//!
//! Models live with their subject (`repos`, `worktrees`, `linear`), not
//! here. The schema is `migrations/`, run when a database is opened.

mod sqlite;
pub mod types;

use std::ops::Deref;
use std::path::Path;

use sqlx::SqlitePool;

pub use sqlite::DatabaseSetupError;
pub use types::{DbText, DbUuid};

/// A connected, migrated SQLite pool. Derefs to [`SqlitePool`], so a
/// query runs on `&**db`.
#[derive(Clone, Debug)]
pub struct Database(SqlitePool);

impl Database {
    /// Open the database file at `path`, making it and its directory if
    /// they aren't there, and bring its schema up to date.
    pub async fn open(path: &Path) -> Result<Self, DatabaseSetupError> {
        Ok(Self(sqlite::open(path).await?))
    }

    /// A private in-memory database, for tests.
    pub async fn in_memory() -> Result<Self, DatabaseSetupError> {
        Ok(Self(sqlite::in_memory().await?))
    }
}

impl Deref for Database {
    type Target = SqlitePool;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
