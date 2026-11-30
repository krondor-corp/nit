//! [`StartIssue`] — move an issue a worker was started on to its team's
//! first started state, if it is not started yet (or done).
//!
//! The worker is running whether or not this lands, so it is a job of
//! its own: Linear being down for a minute delays the move, and does not
//! lose it. A failure is tried again.

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use nit_core::names::{IssueId, RepoName};
use serde::{Deserialize, Serialize};

use crate::linear::Connection;
use crate::state::AppState;
use crate::tasks::{config, worker_name, Task};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StartIssue {
    /// The repo it is worked in: its config says which Linear connection
    /// it is read through.
    pub repo: RepoName,
    pub issue: IssueId,
}

impl Task for StartIssue {
    const WORKER_NAME: &'static str = "start-issue";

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

pub async fn handler(task: StartIssue, state: Data<AppState>) -> Result<(), BoxDynError> {
    let config = state.config().await?;
    let named = config
        .pickup()
        .repos
        .get(&task.repo)
        .and_then(|rules| rules.linear.clone());
    let linear = Connection::pick(named.as_ref(), &state.db)
        .await?
        .open(&state.environment.linear_url);
    let Some(issue) = linear.issue(&task.issue).await? else {
        // Gone from Linear: there is nothing to move.
        tracing::warn!("{} is no longer in Linear: not moved", task.issue);
        return Ok(());
    };
    // In Review is not set back to In Progress; Done is not reopened.
    if !matches!(
        issue.state_type.as_str(),
        "triage" | "backlog" | "unstarted"
    ) {
        tracing::info!("{} is {}: not moved", task.issue, issue.state);
        return Ok(());
    }
    let state_name = linear.start(&issue).await?;
    tracing::info!("moved {} to {state_name}", task.issue);
    Ok(())
}
