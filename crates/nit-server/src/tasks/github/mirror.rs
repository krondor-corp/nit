//! [`MirrorThread`] — the agent's answers in a GitHub review thread,
//! posted there: each of its messages not mirrored yet as a reply, and
//! the thread resolved once the agent has resolved it.
//!
//! A job of its own so GitHub being away delays a mirror rather than
//! losing it: a failure is tried again, and what was posted is recorded
//! (`external_id`), so it is never posted twice.

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use nit_api::threads::{Author, Source, ThreadState};

use crate::github::mutations::reply::Reply;
use crate::github::mutations::resolve::Resolve;
use crate::github::Client;
use crate::state::AppState;
use crate::tasks::{config, worker_name, Task};
use crate::threads::Thread;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MirrorThread {
    pub thread: Uuid,
}

impl Task for MirrorThread {
    const WORKER_NAME: &'static str = "mirror-thread";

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

pub async fn handler(task: MirrorThread, state: Data<AppState>) -> Result<(), BoxDynError> {
    let db = &state.db;
    let thread = Thread::named(task.thread, db).await?;
    let (Source::Github, Some(review)) = (thread.source(), thread.external_id()) else {
        return Ok(());
    };
    let review = review.to_string();
    let github = Client::new(
        &state.environment.github_url,
        state.environment.github_token.as_deref(),
    )
    .await?;
    for mut message in thread.messages(db).await? {
        if message.author() != Author::Agent || message.external_id().is_some() {
            continue;
        }
        let posted = github
            .execute(Reply {
                thread: &review,
                body: message.body(),
            })
            .await?;
        message.mirrored(&posted, db).await?;
    }
    if thread.state() == ThreadState::Resolved {
        github.execute(Resolve { thread: &review }).await?;
    }
    Ok(())
}
