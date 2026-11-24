//! [`PickUp`] — one look for issues to pick up, and acting on what it
//! finds (see [`crate::pickup`]).
//!
//! It never fails as a job: the next look is the retry.

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use serde::{Deserialize, Serialize};

use crate::pickup::Survey;
use crate::state::AppState;
use crate::tasks::{config, worker_name, Task};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PickUp {}

impl Task for PickUp {
    const WORKER_NAME: &'static str = "pick-up";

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

pub async fn handler(_task: PickUp, state: Data<AppState>) -> Result<(), BoxDynError> {
    if let Err(e) = look(&state).await {
        tracing::warn!("pickup: {e}");
    }
    Ok(())
}

/// Nothing is asked of Linear when no repo has rules.
async fn look(state: &AppState) -> Result<(), String> {
    let config = state.config().await.map_err(|e| e.to_string())?;
    if !config.pickup().is_on() {
        return Ok(());
    }
    let acted = Survey::take(state).await?.act(state).await;
    for started in &acted.started {
        tracing::info!(
            "pickup: {} -> {} in {} on {}",
            started.issue,
            started.agent,
            started.repo,
            started.branch
        );
    }
    for failed in &acted.failed {
        tracing::warn!("pickup: {failed}");
    }
    Ok(())
}
