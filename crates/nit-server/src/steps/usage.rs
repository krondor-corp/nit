//! [`TokenUsage`] — the tokens each of the model's messages took, as a
//! worker's transcript says: kept for what a turn cost.

use chrono::{DateTime, Utc};

use nit_core::config::Usage;

use crate::database::{Database, DbUuid};
use crate::worktrees::Worktree;

pub struct TokenUsage;

impl TokenUsage {
    /// Keep what one message of `worker`'s agent took, in `session`,
    /// written `at`. A message read again (its usage is on each of its
    /// lines) is kept once, as it was last read.
    pub async fn record(
        worker: &Worktree,
        usage: &Usage,
        session: Option<&str>,
        at: DateTime<Utc>,
        db: &Database,
    ) -> Result<(), sqlx::Error> {
        let count = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
        sqlx::query(
            "INSERT INTO token_usage (message, worktree_id, repo, branch, session, at, model, \
             input_tokens, output_tokens, cache_creation_input_tokens, cache_read_input_tokens) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT (message) DO UPDATE SET input_tokens = excluded.input_tokens, \
             output_tokens = excluded.output_tokens, \
             cache_creation_input_tokens = excluded.cache_creation_input_tokens, \
             cache_read_input_tokens = excluded.cache_read_input_tokens",
        )
        .bind(&usage.message)
        .bind(DbUuid::from(worker.id()))
        .bind(worker.repo().to_string())
        .bind(worker.branch().to_string())
        .bind(session)
        .bind(at)
        .bind(&usage.model)
        .bind(count(usage.input_tokens))
        .bind(count(usage.output_tokens))
        .bind(count(usage.cache_creation_input_tokens))
        .bind(count(usage.cache_read_input_tokens))
        .execute(&**db)
        .await?;
        Ok(())
    }
}
