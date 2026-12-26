//! [`RunSchedules`] — says every schedule due this minute to its
//! profile's standing worker (see [`crate::schedules`]).

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use chrono::Local;
use serde::{Deserialize, Serialize};

use crate::schedules::Run;
use crate::state::AppState;
use crate::tasks::{config, worker_name, InHand, Task};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunSchedules {}

impl Task for RunSchedules {
    const WORKER_NAME: &'static str = "run-schedules";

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

pub async fn handler(_task: RunSchedules, state: Data<AppState>) -> Result<(), BoxDynError> {
    Run::due(Local::now(), &state).await;
    Ok(())
}
