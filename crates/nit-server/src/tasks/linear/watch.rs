//! [`WatchIssues`] — one look at every worker's issue in Linear (see
//! [`crate::issues`]).
//!
//! It never fails as a job: the next look is the retry.

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use serde::{Deserialize, Serialize};

use crate::issues::Watch;
use crate::state::AppState;
use crate::tasks::{config, worker_name, Task};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchIssues {}

impl Task for WatchIssues {
    const WORKER_NAME: &'static str = "watch-issues";

    fn register(monitor: Monitor, state: AppState) -> Monitor {
        let storage = SqliteStorage::new_with_config(&state.db, &config::<Self>());
        let name = worker_name::<Self>(&state);
        monitor.register(move |_| {
            WorkerBuilder::new(&name)
                .backend(storage.clone())
                .data(state.clone())
                .build(handler)
        })
    }
}

pub async fn handler(_task: WatchIssues, state: Data<AppState>) -> Result<(), BoxDynError> {
    match Watch::look(&state).await {
        Ok(watched) => {
            for failed in &watched.failed {
                tracing::warn!("issues: {failed}");
            }
        }
        Err(e) => tracing::warn!("issues: {e}"),
    }
    Ok(())
}
