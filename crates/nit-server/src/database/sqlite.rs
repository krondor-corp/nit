//! Opening SQLite: the pool's settings, and the migrations.

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::Duration;

use sqlx::migrate::{MigrateError, Migrator};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};
use sqlx::SqlitePool;

/// Every migration, embedded at compile time.
static MIGRATOR: Migrator = sqlx::migrate!("./migrations");

/// How many connections the daemon keeps to its database file.
const MAX_CONNECTIONS: u32 = 8;

/// How long a write waits for another's to finish before it fails with
/// "database is locked". Short enough that a job worker whose keep-alive
/// waits this long is not yet taken for dead (`tasks::ORPHANED_AFTER`).
const BUSY_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, thiserror::Error)]
pub enum DatabaseSetupError {
    #[error("database unavailable: {0}")]
    Unavailable(#[from] sqlx::Error),
    #[error("migration failed: {0}")]
    MigrationFailed(MigrateError),
    /// Its schema is not one this binary's migrations lead on from.
    #[error(
        "the database {path} was made by another version of nit, and this one has no \
         upgrade from it. To start afresh, move it aside, and remove what SQLite keeps \
         beside it: `mv {path} {path}.old; rm -f {path}-wal {path}-shm`. Its threads and its \
         record of workers go with it; worktrees and branches stay as they are"
    )]
    OtherVersion { path: String },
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
        // Synced to disk at a checkpoint, not at every commit, which holds
        // the write lock for as long as a busy disk takes. The database is
        // whole either way; a machine that loses power (not a daemon that
        // dies) can lose its last commits.
        .synchronous(SqliteSynchronous::Normal)
        .busy_timeout(BUSY_TIMEOUT)
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new()
        .max_connections(MAX_CONNECTIONS)
        .connect_with(options)
        .await?;
    match MIGRATOR.run(&pool).await {
        Ok(()) => Ok(pool),
        // A migration it has applied is not among these, or is not as
        // these have it: another version's schema.
        Err(MigrateError::VersionMissing(_) | MigrateError::VersionMismatch(_)) => {
            Err(DatabaseSetupError::OtherVersion {
                path: path.display().to_string(),
            })
        }
        Err(error) => Err(DatabaseSetupError::MigrationFailed(error)),
    }
}
