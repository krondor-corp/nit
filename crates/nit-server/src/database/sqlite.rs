//! Opening SQLite: the pool's settings, and the migrations.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use sqlx::migrate::{MigrateError, Migrator};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions};
use sqlx::SqlitePool;

/// Every migration, embedded at compile time.
static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// How many connections the daemon keeps to its database file.
const MAX_CONNECTIONS: u32 = 8;

#[derive(Debug, thiserror::Error)]
pub enum DatabaseSetupError {
    #[error("database unavailable: {0}")]
    Unavailable(#[from] sqlx::Error),
    #[error("migration failed: {0}")]
    MigrationFailed(#[from] MigrateError),
    #[error("could not make the database's directory: {0}")]
    Directory(#[from] io::Error),
}

pub(super) async fn open(path: &Path) -> Result<SqlitePool, DatabaseSetupError> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
        // Only this account reads it: the database, its WAL and the
        // files beside it are its own.
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    }
    let options = SqliteConnectOptions::new()
        .filename(path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .connect_with(options)
        .await?;
    migrated(pool).await
}

async fn migrated(pool: SqlitePool) -> Result<SqlitePool, DatabaseSetupError> {
    MIGRATOR.run(&pool).await?;
    Ok(pool)
}
