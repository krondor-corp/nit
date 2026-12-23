//! [`Delivery`] — handing threads to a worker's agent, and seeing that
//! each gets an answer.
//!
//! What the agent is given is one line: how many threads, their ids, and
//! what to do with them. It reads each with nit's `thread_get` tool (or
//! finds them with `thread_ls`) and answers each with the others, so nothing long is typed into a
//! terminal and any harness that runs nit's MCP server works the same.
//!
//! How it reaches the agent depends on what the agent is doing:
//!
//! * **Stopping**: the Stop hook is told to keep it going with the line
//!   ([`Delivery::at_stop`]). Nothing is typed.
//! * **Idle**: the line is typed into its session.
//! * **Gone**: the worker's session is resumed with the line as its
//!   prompt. The agent keeps what it knew.
//! * **Working, or being set up**: nothing yet; it is given them when it
//!   stops.
//!
//! An agent that stops with threads it was given and has not answered is
//! kept going, up to [`MAX_HELD`] times in a row; then nit hands them back
//! to you for it, saying so.

use uuid::Uuid;

use nit_api::threads::Source;
use nit_api::worktrees::{Activity, Phase, WorktreeState};

use super::thread::{Thread, ThreadError};
use crate::mux::MuxError;
use crate::state::AppState;
use crate::tasks::SendTelegram;
use crate::worktrees::{NewAgent, Want, Worktree, WorktreeError};

/// How many stops in a row an agent is kept from with threads it has not
/// answered, before nit hands them back to you.
pub const MAX_HELD: u32 = 3;

#[derive(Debug, thiserror::Error)]
pub enum DeliveryError {
    #[error(transparent)]
    Thread(#[from] ThreadError),
    #[error(transparent)]
    Worktree(#[from] WorktreeError),
    #[error("could not type into the session: {0}")]
    Mux(#[from] MuxError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

pub struct Delivery;

impl Delivery {
    /// The line an agent is given for `threads`.
    pub fn notice(threads: &[Thread]) -> String {
        format!(
            "nit: {} for you ({}). Read each with nit's thread_get tool, then answer each \
             before you stop: thread_say (an answer, or a question back) or thread_close \
             (resolved: what you did, and the commit that did it; ignored: why not). \
             thread_ls lists every thread of yours.",
            count(threads.len()),
            ids(threads),
        )
    }

    /// The agent is stopping: what it is to do first, if anything. Its
    /// unanswered threads come first; then any waiting to be delivered,
    /// which are given to it now.
    pub async fn at_stop(
        worktree: &mut Worktree,
        state: &AppState,
    ) -> Result<Option<String>, DeliveryError> {
        let db = &state.db;
        // What is waiting is read first: one given meanwhile by another
        // delivery (typed in as the agent stopped) is unanswered by the
        // time that is read, so neither list misses it.
        let mut waiting = Thread::ls_deliverable(worktree.id(), db).await?;
        let unanswered = Thread::ls_unanswered(worktree.id(), db).await?;
        if !unanswered.is_empty() {
            if worktree.stops_held() < MAX_HELD {
                worktree.hold_stop(db).await?;
                return Ok(Some(format!(
                    "nit: you have not answered {} ({}). Answer each with thread_say or \
                     thread_close before you stop; thread_ls lists them.",
                    count(unanswered.len()),
                    ids(&unanswered),
                )));
            }
            let note = format!("nit: the agent stopped {MAX_HELD} times without answering this.");
            let mut telling = false;
            for mut thread in unanswered {
                waiting.retain(|w| w.id() != thread.id());
                thread.hand_back(&note, db).await?;
                telling |= thread.source() == Source::Telegram;
            }
            // Its person on Telegram is told now, not at the next tick.
            // If this can't be queued, the tick still sends it.
            if telling {
                if let Err(e) = state.tasks.push(SendTelegram {}).await {
                    tracing::warn!("could not have the hand-back sent to Telegram: {e}");
                }
            }
        }
        worktree.release_stops(db).await?;
        if waiting.is_empty() {
            return Ok(None);
        }
        // Each is the agent's now, whichever delivery marks it so.
        Thread::given(&waiting, db).await?;
        Ok(Some(Self::notice(&waiting)))
    }

    /// Deliver whatever is waiting for a worker, as its agent can take it
    /// now: typed if it is idle, by resuming its session if that has
    /// ended. A working agent is given it when it stops; until then the
    /// threads wait, and nothing is recorded.
    pub async fn now(worktree: Uuid, state: &AppState) -> Result<(), DeliveryError> {
        let db = &state.db;
        let Some(mut worktree) = Worktree::find_by_id(worktree, db).await? else {
            return Ok(());
        };
        let waiting = Thread::ls_deliverable(worktree.id(), db).await?;
        if waiting.is_empty() {
            return Ok(());
        }
        worktree.observe(state).await;
        match (worktree.state(), worktree.phase()) {
            (WorktreeState::Running, _) => {
                if worktree.activity() == Some(Activity::Idle) {
                    Self::type_in(&worktree, &waiting, state).await?;
                }
                Ok(())
            }
            (WorktreeState::Exited | WorktreeState::Ready, _)
            | (WorktreeState::Failed, Some(Phase::Session)) => {
                Self::resume(&mut worktree, &waiting, state).await
            }
            // Being set up, or its worktree failed to be made: it is
            // given them when an agent there stops.
            _ => Ok(()),
        }
    }

    /// Type the line into the idle agent's session. The threads are its
    /// once it is typed: if it can't be, they wait, as they were.
    async fn type_in(
        worktree: &Worktree,
        waiting: &[Thread],
        state: &AppState,
    ) -> Result<(), DeliveryError> {
        let Some(session) = worktree.session() else {
            return Ok(());
        };
        state.mux.send(session, &Self::notice(waiting)).await?;
        Thread::given(waiting, &state.db).await?;
        Ok(())
    }

    /// The worker's session, resumed in the harness it was started in,
    /// with the line as its prompt. (A worktree with no worker yet gets
    /// one, started as a spawn would.) The threads are its once that is
    /// queued.
    async fn resume(
        worktree: &mut Worktree,
        waiting: &[Thread],
        state: &AppState,
    ) -> Result<(), DeliveryError> {
        let db = &state.db;
        let parent = match worktree.parent() {
            Some(branch) => Worktree::find_by_branch(worktree.repo(), branch, db).await?,
            None => None,
        };
        let agent = worktree.agent().cloned();
        let wanted = NewAgent {
            parent: parent.as_ref(),
            pr_mode: None,
            agent: agent.as_ref(),
        };
        match worktree.want_agent(&wanted, Phase::Session, db).await {
            Ok(()) => {}
            // Something else is starting an agent there: it is given them
            // when that agent stops.
            Err(WorktreeError::Busy { .. }) => return Ok(()),
            Err(e) => return Err(e.into()),
        }
        let want = Want::Agent {
            prompt: Some(Self::notice(waiting)),
        };
        worktree.queue_set_up(want, state).await?;
        Thread::given(waiting, db).await?;
        Ok(())
    }
}

fn count(n: usize) -> String {
    if n == 1 {
        "1 thread".to_string()
    } else {
        format!("{n} threads")
    }
}

fn ids(threads: &[Thread]) -> String {
    threads
        .iter()
        .map(|thread| thread.id().to_string())
        .collect::<Vec<_>>()
        .join(", ")
}
