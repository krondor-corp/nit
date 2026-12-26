//! [`PickUp`] — one look for issues to pick up, and acting on what it
//! finds (see [`crate::pickup`]).
//!
//! It never fails as a job: the next look is the retry.

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use serde::{Deserialize, Serialize};

use crate::pickup::Survey;
use crate::state::AppState;
use crate::tasks::{config, worker_name, InHand, Task};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PickUp {}

impl Task for PickUp {
    const WORKER_NAME: &'static str = "pick-up";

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

pub async fn handler(_task: PickUp, state: Data<AppState>) -> Result<(), BoxDynError> {
    if let Err(e) = look(&state).await {
        tracing::warn!("pickup: {e}");
    }
    Ok(())
}

/// Nothing is asked of Linear when no project has rules.
async fn look(state: &AppState) -> Result<(), String> {
    let config = state.config().await.map_err(|e| e.to_string())?;
    if !config.picks_up() {
        return Ok(());
    }
    let acted = Survey::pick_up(state).await?;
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
