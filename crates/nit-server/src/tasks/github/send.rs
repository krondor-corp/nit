//! [`SendOutbox`] — posts what the outbox holds to GitHub, one row at a
//! time (see [`crate::outbox`]).
//!
//! Queued whenever the agent answers a thread from GitHub, and every
//! minute by the scheduler, which is the retry: a post that fails ends
//! this run, and its row is tried again on the next.

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use serde::{Deserialize, Serialize};

use nit_api::threads::Source;

use crate::github::mutations::reply::Reply;
use crate::github::mutations::resolve::Resolve;
use crate::github::{signed, Client, GitHubError};
use crate::outbox::{Channel, Entry, Kind, Outbox, MOST_TRIES};
use crate::state::AppState;
use crate::tasks::{config, worker_name, InHand, Task};
use crate::threads::{Message, Thread};
use crate::worktrees::Worktree;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendOutbox {}

impl Task for SendOutbox {
    const WORKER_NAME: &'static str = "send-outbox";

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

pub async fn handler(_task: SendOutbox, state: Data<AppState>) -> Result<(), BoxDynError> {
    let db = &state.db;
    // Before anything is claimed: with no login there is nothing to try.
    let github = match Client::new(
        &state.environment.github_url,
        state.environment.github_token.as_deref(),
    )
    .await
    {
        Ok(github) => github,
        Err(error) => {
            tracing::warn!("outbox: {error}");
            return Ok(());
        }
    };
    while let Some(entry) = Outbox::claim(Channel::GitHub, &[], db).await? {
        match send(&entry, &github, &state).await {
            Ok(()) => Outbox::sent(&entry, db).await?,
            // Tried again on the next run, not in a loop now.
            Err(NotSent::NotTried(error)) => {
                tracing::warn!("outbox: {error}");
                Outbox::release(&entry, &error, db).await?;
                return Ok(());
            }
            Err(NotSent::Refused(error)) => {
                tracing::warn!("outbox: {error}");
                if Outbox::not_sent(&entry, &error, db).await? {
                    give_up(&entry, &error, &state).await;
                }
                return Ok(());
            }
        }
    }
    Ok(())
}

/// Why a row was not posted.
enum NotSent {
    /// GitHub could not be asked, or could not answer: not the row's
    /// fault, and not a try.
    NotTried(String),
    /// It was asked and said no, or the row can't be posted as it is.
    Refused(String),
}

impl From<GitHubError> for NotSent {
    fn from(error: GitHubError) -> Self {
        let said = error.to_string();
        match error {
            GitHubError::NoToken(_) | GitHubError::Http(_) | GitHubError::NoData => {
                NotSent::NotTried(said)
            }
            GitHubError::Status { status, .. } if status >= 500 || status == 429 => {
                NotSent::NotTried(said)
            }
            _ => NotSent::Refused(said),
        }
    }
}

impl From<sqlx::Error> for NotSent {
    fn from(error: sqlx::Error) -> Self {
        NotSent::NotTried(error.to_string())
    }
}

/// A row out of tries: said in its thread, where you will see it.
async fn give_up(entry: &Entry, error: &str, state: &AppState) {
    let what = match entry.kind() {
        Kind::Reply => "post this reply to",
        Kind::Resolve => "resolve this on",
        Kind::Tell => "post this message for Telegram to",
    };
    let note = format!(
        "nit: could not {what} GitHub after {MOST_TRIES} tries, and has stopped trying: {error}"
    );
    let noted = match Thread::named(entry.thread(), &state.db).await {
        Ok(mut thread) => thread
            .note(&note, &state.db)
            .await
            .map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    if let Err(e) = noted {
        tracing::warn!("outbox: {note} (and it could not be said in its thread: {e})");
    }
}

/// Post one row.
async fn send(entry: &Entry, github: &Client, state: &AppState) -> Result<(), NotSent> {
    let db = &state.db;
    let refused = |what: &str| NotSent::Refused(what.to_string());
    let thread = Thread::named(entry.thread(), db)
        .await
        .map_err(|e| refused(&e.to_string()))?;
    let (Source::Github, Some(review)) = (thread.source(), thread.external_id()) else {
        return Err(refused(&format!(
            "thread {} is not from GitHub",
            thread.id()
        )));
    };
    match entry.kind() {
        Kind::Reply => {
            let id = entry
                .message()
                .ok_or_else(|| refused("a reply with no message"))?;
            let mut message = Message::by_id(id, db)
                .await?
                .ok_or_else(|| refused("its message is gone"))?;
            let worktree = match thread.worktree() {
                Some(id) => Worktree::find_by_id(id, db).await?,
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
                .await?;
            Ok(message.mirrored(&posted, db).await?)
        }
        Kind::Resolve => Ok(github.execute(Resolve { thread: review }).await?),
        Kind::Tell => Err(refused("a message for Telegram, not GitHub")),
    }
}
