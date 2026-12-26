//! [`SetUpWorktree`] — take a worktree through its setup, from the phase
//! it is at.
//!
//! The outcome is the row: a failed checkout or a session that will not
//! start is recorded on the worktree and the job succeeds, since doing
//! it again would fail the same way. Only a failure to record anything
//! fails the job, and it is tried again.

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use nit_api::worktrees::WorktreeState;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::state::AppState;
use crate::tasks::{config, worker_name, InHand, Task};
use crate::worktrees::{Want, Worktree};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SetUpWorktree {
    pub worktree: Uuid,
    pub want: Want,
}

impl Task for SetUpWorktree {
    const WORKER_NAME: &'static str = "set-up-worktree";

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

pub async fn handler(task: SetUpWorktree, state: Data<AppState>) -> Result<(), BoxDynError> {
    let Some(worktree) = Worktree::find_by_id(task.worktree, &state.db).await? else {
        // Removed before it was set up.
        return Ok(());
    };
    if worktree.state() != WorktreeState::Starting {
        // Set up already: this is a job run again after it finished.
        return Ok(());
    }
    worktree.set_up(task.want, &state).await?;
    Ok(())
}
