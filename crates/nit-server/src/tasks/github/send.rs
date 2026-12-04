//! [`SendOutbox`] — posts what the outbox holds to GitHub, one row at a
//! time (see [`crate::outbox`]).
//!
//! Queued whenever the agent answers a thread from GitHub, and every
//! minute by the scheduler, which is the retry: a post that fails ends
//! this run, and its row is tried again on the next.

use std::error::Error;

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use serde::{Deserialize, Serialize};

use nit_api::threads::Source;

use crate::github::mutations::reply::Reply;
use crate::github::mutations::resolve::Resolve;
use crate::github::{signed, Client};
use crate::outbox::{Entry, Kind, Outbox};
use crate::state::AppState;
use crate::tasks::{config, worker_name, Task};
use crate::threads::{Message, Thread};
use crate::worktrees::Worktree;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendOutbox {}

impl Task for SendOutbox {
    const WORKER_NAME: &'static str = "send-outbox";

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

pub async fn handler(_task: SendOutbox, state: Data<AppState>) -> Result<(), BoxDynError> {
    let db = &state.db;
    let mut github = None;
    while let Some(entry) = Outbox::claim(db).await? {
        if github.is_none() {
            let client = Client::new(
                &state.environment.github_url,
                state.environment.github_token.as_deref(),
            )
            .await;
            match client {
                Ok(client) => github = Some(client),
                Err(e) => {
                    Outbox::not_sent(&entry, &e.to_string(), db).await?;
                    return Ok(());
                }
            }
        }
        let client = github.as_ref().expect("made above");
        match send(&entry, client, &state).await {
            Ok(()) => Outbox::sent(&entry, db).await?,
            Err(error) => {
                tracing::warn!("outbox: {error}");
                Outbox::not_sent(&entry, &error, db).await?;
                // Tried again on the next run, not in a loop now.
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Post one row.
async fn send(entry: &Entry, github: &Client, state: &AppState) -> Result<(), String> {
    let db = &state.db;
    let said = |e: &dyn Error| e.to_string();
    let thread = Thread::named(entry.thread(), db)
        .await
        .map_err(|e| said(&e))?;
    let (Source::Github, Some(review)) = (thread.source(), thread.external_id()) else {
        return Err(format!("thread {} is not from GitHub", thread.id()));
    };
    match entry.kind() {
        Kind::Reply => {
            let id = entry.message().ok_or("a reply with no message")?;
            let mut message = Message::by_id(id, db)
                .await
                .map_err(|e| said(&e))?
                .ok_or("its message is gone")?;
            let worktree = match thread.worktree() {
                Some(id) => Worktree::find_by_id(id, db).await.map_err(|e| said(&e))?,
                None => None,
            };
            let who = worktree
                .and_then(|w| w.run())
                .map_or_else(|| "an agent".to_string(), |run| run.who());
            let body = signed(message.body(), &who);
            let posted = github
                .execute(Reply {
                    thread: review,
                    body: &body,
                })
                .await
                .map_err(|e| said(&e))?;
            message.mirrored(&posted, db).await.map_err(|e| said(&e))
        }
        Kind::Resolve => github
            .execute(Resolve { thread: review })
            .await
            .map_err(|e| said(&e)),
    }
}
