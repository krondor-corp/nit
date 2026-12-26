//! [`PruneJobs`] — keep the job queue small.
//!
//! Apalis keeps a row for every job that finished, and a worker row for
//! every run of the daemon (each run's workers have names of their own),
//! and deletes neither. Failed jobs are kept, to be looked at.

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use serde::{Deserialize, Serialize};

use crate::database::Database;
use crate::schedules::Run;
use crate::state::AppState;
use crate::tasks::{config, worker_name, InHand, Task};

/// How long the record of a finished job, or of a worker no longer
/// running, is kept, in seconds.
const KEEP_SECS: i64 = 24 * 60 * 60;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PruneJobs {}

impl Task for PruneJobs {
    const WORKER_NAME: &'static str = "prune-jobs";

    fn register(monitor: Monitor, state: AppState, in_hand: &InHand) -> Monitor {
        let storage = SqliteStorage::new_with_config(&state.db, &config::<Self>());
        let name = worker_name::<Self>();
        let in_hand = in_hand.clone();
        monitor.register(move |_| {
            WorkerBuilder::new(&name)
                .backend(storage.clone())
                .data(state.clone())
                .layer(in_hand.clone())
                .build(handler)
        })
    }
}

pub async fn handler(_task: PruneJobs, state: Data<AppState>) -> Result<(), BoxDynError> {
    let jobs = prune_done_jobs(&state.db).await?;
    let workers = prune_gone_workers(&state.db).await?;
    Run::prune(&state.db).await?;
    if jobs + workers > 0 {
        tracing::info!(jobs, workers, "pruned the job queue");
    }
    Ok(())
}

/// Delete jobs that finished more than [`KEEP_SECS`] ago. The `Jobs`
/// table comes from the copied Apalis migrations.
async fn prune_done_jobs(db: &Database) -> Result<u64, sqlx::Error> {
    let done = sqlx::query(
        "DELETE FROM Jobs WHERE status = 'Done' AND done_at < strftime('%s', 'now') - ?",
    )
    .bind(KEEP_SECS)
    .execute(&**db)
    .await?;
    Ok(done.rows_affected())
}

/// Delete workers unseen for [`KEEP_SECS`] that no job still names.
async fn prune_gone_workers(db: &Database) -> Result<u64, sqlx::Error> {
    let done = sqlx::query(
        "DELETE FROM Workers WHERE last_seen < strftime('%s', 'now') - ? \
         AND id NOT IN (SELECT lock_by FROM Jobs WHERE lock_by IS NOT NULL)",
    )
    .bind(KEEP_SECS)
    .execute(&**db)
    .await?;
    Ok(done.rows_affected())
}
