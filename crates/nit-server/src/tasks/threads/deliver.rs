//! [`DeliverThreads`] — hand a worker whatever threads are waiting for
//! it, as its agent can take them now (see [`crate::threads::delivery`]).
//!
//! Queued when a thread is started, followed up or sent in a review. A
//! failure to reach the session is tried again, and the threads stay
//! waiting meanwhile, with nothing in their history; an agent that is
//! working is not a failure: it is given them when it stops.

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::state::AppState;
use crate::tasks::{config, worker_name, InHand, Task};
use crate::threads::Delivery;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeliverThreads {
    pub worktree: Uuid,
}

impl Task for DeliverThreads {
    const WORKER_NAME: &'static str = "deliver-threads";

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

pub async fn handler(task: DeliverThreads, state: Data<AppState>) -> Result<(), BoxDynError> {
    Delivery::now(task.worktree, &state).await?;
    Ok(())
}
