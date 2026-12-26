//! [`CompleteIssue`] — move the issue of a worker in a home to its team's
//! first completed state, its agent having closed its task as resolved:
//! with no PR to merge, that is what says the work is done.
//!
//! A job of its own: Linear being down delays the move, and does not lose
//! it. Apalis tries a failed job again at once and only a few times, so a
//! move that fails is queued anew for [`AGAIN_AFTER`], for as long as the
//! worker is there and its task stays resolved: with the issue left open,
//! nothing else would end that worker. The worker is ended
//! by the look at its issue that follows ([`crate::issues`]), not here.

use std::time::Duration;

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use nit_api::linear::IssueState;
use nit_api::threads::ThreadState;
use nit_core::names::{IssueId, RepoName};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::linear::IssueChange;
use crate::state::AppState;
use crate::tasks::{config, worker_name, InHand, Task};
use crate::threads::Thread;

/// How long after a move that failed it is tried again.
const AGAIN_AFTER: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompleteIssue {
    /// The profile's home it is worked in, by its place's name.
    pub repo: RepoName,
    pub issue: IssueId,
    /// The task thread that was resolved.
    pub thread: Uuid,
}

impl Task for CompleteIssue {
    const WORKER_NAME: &'static str = "complete-issue";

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

pub async fn handler(task: CompleteIssue, state: Data<AppState>) -> Result<(), BoxDynError> {
    // Reopened before this got through: there is more to do.
    let thread = Thread::named(task.thread, &state.db).await?;
    if thread.state() != ThreadState::Resolved {
        tracing::info!("{}'s task was reopened: not moved", task.issue);
        return Ok(());
    }
    match complete(&task, &state).await {
        Err(e) if thread.worktree().is_some() => {
            tracing::warn!("{} is not completed yet: {e}", task.issue);
            state.tasks.push_in(AGAIN_AFTER, task).await?;
            Ok(())
        }
        tried => tried,
    }
}

/// Move the issue, unless it is closed already, or gone.
async fn complete(task: &CompleteIssue, state: &AppState) -> Result<(), BoxDynError> {
    let linear = state.linear_in_repo(&task.repo, task.issue.team()).await?;
    let Some(issue) = linear.issue(&task.issue).await? else {
        tracing::warn!("{} is no longer in Linear: not moved", task.issue);
        return Ok(());
    };
    if issue.state.is_done() {
        tracing::info!("{} is {}: not moved", task.issue, issue.state);
        return Ok(());
    }
    let done = IssueChange {
        state: Some(IssueState::Completed),
        ..IssueChange::default()
    };
    linear.change(&issue, &done).await?;
    tracing::info!("moved {} to completed", task.issue);
    Ok(())
}
