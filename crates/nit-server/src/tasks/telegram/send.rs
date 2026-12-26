//! [`SendTelegram`] — sends what the outbox holds for Telegram, one row
//! at a time (see [`crate::outbox`]): what a profile's standing worker
//! said in its thread from Telegram, to the profile's person.
//!
//! Queued whenever the agent says something in such a thread, and every
//! minute by the scheduler, which is the retry.

use apalis::prelude::{BoxDynError, Data, Monitor, WorkerBuilder};
use apalis_sqlite::SqliteStorage;
use serde::{Deserialize, Serialize};

use crate::outbox::{Channel, Entry, Outbox, MOST_TRIES};
use crate::state::AppState;
use crate::tasks::{config, worker_name, InHand, Task};
use crate::telegram::{parts, Bot, ChatLog, TelegramError};
use crate::threads::{Message, Thread};
use crate::worktrees::Worktree;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SendTelegram {}

impl Task for SendTelegram {
    const WORKER_NAME: &'static str = "send-telegram";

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

pub async fn handler(_task: SendTelegram, state: Data<AppState>) -> Result<(), BoxDynError> {
    let db = &state.db;
    // The threads a row could not be sent for in this run: each is left
    // for the next, and the others' rows go on (another profile's bot
    // is not held up by this one's).
    let mut stuck = Vec::new();
    while let Some(entry) = Outbox::claim(Channel::Telegram, &stuck, db).await? {
        match send(&entry, &state).await {
            Ok(()) => Outbox::sent(&entry, db).await?,
            Err(NotSent::NotTried(error)) => {
                tracing::warn!("telegram: {error}");
                Outbox::release(&entry, &error, db).await?;
                stuck.push(entry.thread());
            }
            Err(NotSent::Refused(error)) => {
                tracing::warn!("telegram: {error}");
                if Outbox::not_sent(&entry, &error, db).await? {
                    give_up(&entry, &error, &state).await;
                }
                stuck.push(entry.thread());
            }
        }
    }
    Ok(())
}

/// Why a row was not sent.
enum NotSent {
    /// Telegram could not be asked, or could not answer: not the row's
    /// fault, and not a try.
    NotTried(String),
    /// It was asked and said no, or the row can't be sent as it is.
    Refused(String),
}

impl From<TelegramError> for NotSent {
    fn from(error: TelegramError) -> Self {
        match error.passing() {
            true => NotSent::NotTried(error.to_string()),
            false => NotSent::Refused(error.to_string()),
        }
    }
}

impl From<sqlx::Error> for NotSent {
    fn from(error: sqlx::Error) -> Self {
        NotSent::NotTried(error.to_string())
    }
}

/// A row out of tries: said in its thread, where you will see it in nit.
async fn give_up(entry: &Entry, error: &str, state: &AppState) {
    let note = format!(
        "nit: could not send this to Telegram after {MOST_TRIES} tries, and has stopped \
         trying: {error}"
    );
    let noted = match Thread::named(entry.thread(), &state.db).await {
        Ok(mut thread) => thread
            .note(&note, &state.db)
            .await
            .map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };
    if let Err(e) = noted {
        tracing::warn!("telegram: {note} (and it could not be said in its thread: {e})");
    }
}

/// Send one row: its message, to the person of the profile whose
/// standing worker said it, as the config has the profile now.
async fn send(entry: &Entry, state: &AppState) -> Result<(), NotSent> {
    let db = &state.db;
    let refused = |what: &str| NotSent::Refused(what.to_string());
    let thread = Thread::named(entry.thread(), db)
        .await
        .map_err(|e| refused(&e.to_string()))?;
    let id = entry
        .message()
        .ok_or_else(|| refused("nothing to send: it has no message"))?;
    let message = Message::by_id(id, db)
        .await?
        .ok_or_else(|| refused("its message is gone"))?;
    let worktree = match thread.worktree() {
        Some(id) => Worktree::find_by_id(id, db).await?,
        None => None,
    };
    let profile = worktree
        .as_ref()
        .and_then(Worktree::standing_for)
        .ok_or_else(|| refused("its standing worker is gone"))?;
    let config = state.config().await.map_err(|e| refused(&e.to_string()))?;
    let telegram = config
        .profile(profile)
        .ok()
        .and_then(|profile| profile.home()?.telegram())
        .ok_or_else(|| {
            refused(&format!(
                "the profile `{profile}` has no `telegram` in the config any more"
            ))
        })?;
    let bot = Bot::read(&state.environment.telegram_url, telegram)?;
    let parts = parts(message.body());
    // Taken up where an earlier try stopped: a part that was sent is
    // not sent again. Only the first is a reply to what it answers.
    for (index, part) in parts.iter().enumerate().skip(entry.progress()) {
        let answering = match index {
            0 => ChatLog::unanswered(thread.id(), db).await?,
            _ => None,
        };
        let number = bot.say(telegram.user(), part, answering).await?;
        Outbox::progressed(entry, index + 1, db).await?;
        // Kept so a reply to it finds this thread. Not keeping it is not
        // a reason to say it again.
        if let Err(e) = ChatLog::keep(profile, number, thread.id(), false, db).await {
            tracing::warn!("telegram: {e}");
        }
    }
    Ok(())
}
