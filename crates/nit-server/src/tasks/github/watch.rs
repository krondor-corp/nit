//! [`WatchPrs`] — one look at every worker's PR (see [`crate::prs`]).
//!
//! It never fails as a job: the next look is the retry.

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use serde::{Deserialize, Serialize};

use crate::prs::Watch;
use crate::state::AppState;
use crate::tasks::{config, worker_name, InHand, Task};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchPrs {}

impl Task for WatchPrs {
    const WORKER_NAME: &'static str = "watch-prs";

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

pub async fn handler(_task: WatchPrs, state: Data<AppState>) -> Result<(), BoxDynError> {
    match Watch::look(&state).await {
        Ok(watched) => {
            for failed in &watched.failed {
                tracing::warn!("prs: {failed}");
            }
        }
        Err(e) => tracing::warn!("prs: {e}"),
    }
    Ok(())
}
