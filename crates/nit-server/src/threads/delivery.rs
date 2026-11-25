//! [`Delivery`] — handing threads to a worker's agent, and seeing that
//! each gets an answer.
//!
//! What the agent is given is one line: how many threads, their ids, and
//! what to do with them. It reads each with nit's `thread_get` tool and
//! answers each with the others, so nothing long is typed into a
//! terminal and any harness that runs nit's MCP server works the same.
//!
//! How it reaches the agent depends on what the agent is doing:
//!
//! * **Stopping**: the Stop hook is told to keep it going with the line
//!   ([`Delivery::at_stop`]). Nothing is typed.
//! * **Idle**: the line is typed into its session.
//! * **Gone**: a new conversation is started in the worktree with the
//!   line as its prompt.
//! * **Working, or being set up**: nothing yet; it is given them when it
//!   stops.
//!
//! An agent that stops with threads it was given and has not answered is
//! kept going, up to [`MAX_HELD`] times in a row; then nit escalates them
//! to you for it, saying so.

use uuid::Uuid;

use nit_api::threads::Author;
use nit_api::worktrees::{Activity, Phase, WorktreeState};

use super::thread::{Thread, ThreadError};
use crate::mux::MuxError;
use crate::state::AppState;
use crate::worktrees::{NewAgent, Want, Worktree, WorktreeError};

/// How many stops in a row an agent is kept from with threads it has not
/// answered, before nit escalates them.
pub const MAX_HELD: u32 = 3;

/// How a thread reached the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveredBy {
    /// Given to it as it stopped.
    Stop,
    /// Typed into its idle session.
    Typed,
    /// The prompt of a new conversation.
    Started,
}

impl DeliveredBy {
    pub const fn as_str(self) -> &'static str {
        match self {
            DeliveredBy::Stop => "stop",
            DeliveredBy::Typed => "typed",
            DeliveredBy::Started => "started",
        }
    }
}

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
             before you stop: thread_reply (an answer, or a question back), thread_resolve \
             (say what you did, and the commit that did it), thread_ignore (say why not), or \
             thread_escalate (when a person has to decide).",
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
        let unanswered = Thread::ls_unanswered(worktree.id(), db).await?;
        if !unanswered.is_empty() {
            if worktree.stops_held() < MAX_HELD {
                worktree.hold_stop(db).await?;
                return Ok(Some(format!(
                    "nit: you have not answered {} ({}). Answer each with thread_reply, \
                     thread_resolve, thread_ignore or thread_escalate before you stop.",
                    count(unanswered.len()),
                    ids(&unanswered),
                )));
            }
            let note = format!(
                "The agent stopped {MAX_HELD} times without answering this, so nit is handing \
                 it to you."
            );
            for mut thread in unanswered {
                thread.escalate(Author::Nit, &note, db).await?;
            }
        }
        worktree.release_stops(db).await?;
        let given = Thread::claim_deliverable(worktree.id(), DeliveredBy::Stop, db).await?;
        if given.is_empty() {
            return Ok(None);
        }
        Ok(Some(Self::notice(&given)))
    }

    /// Deliver whatever is waiting for a worker, as its agent can take it
    /// now: typed if it is idle, as a new conversation if its session is
    /// gone. A working agent is given it when it stops.
    pub async fn now(worktree: Uuid, state: &AppState) -> Result<(), DeliveryError> {
        let db = &state.db;
        let Some(mut worktree) = Worktree::find_by_id(worktree, db).await? else {
            return Ok(());
        };
        if !Thread::any_deliverable(worktree.id(), db).await? {
            return Ok(());
        }
        worktree.observe(state.mux.as_ref(), db).await;
        match (worktree.state(), worktree.phase()) {
            (WorktreeState::Running, _) => {
                if worktree.activity() == Some(Activity::Idle) {
                    Self::type_in(&worktree, state).await?;
                }
                Ok(())
            }
            (WorktreeState::Exited | WorktreeState::Ready, _)
            | (WorktreeState::Failed, Some(Phase::Session)) => {
                Self::start_conversation(&mut worktree, state).await
            }
            // Being set up, or its worktree failed to be made: it is
            // given them when an agent there stops.
            _ => Ok(()),
        }
    }

    async fn type_in(worktree: &Worktree, state: &AppState) -> Result<(), DeliveryError> {
        let Some(session) = worktree.session() else {
            return Ok(());
        };
        let mut given =
            Thread::claim_deliverable(worktree.id(), DeliveredBy::Typed, &state.db).await?;
        if given.is_empty() {
            return Ok(());
        }
        if let Err(e) = state.mux.send(session, &Self::notice(&given)).await {
            for thread in &mut given {
                thread.undeliver(&state.db).await?;
            }
            return Err(e.into());
        }
        Ok(())
    }

    /// A new conversation in the worktree, by the agent it had, with the
    /// line as its prompt. The old conversation's context is not carried
    /// over: that is the safe default.
    async fn start_conversation(
        worktree: &mut Worktree,
        state: &AppState,
    ) -> Result<(), DeliveryError> {
        let db = &state.db;
        let mut given = Thread::claim_deliverable(worktree.id(), DeliveredBy::Started, db).await?;
        if given.is_empty() {
            return Ok(());
        }
        let notice = Self::notice(&given);
        let parent = match worktree.parent() {
            Some(branch) => Worktree::find_by_branch(worktree.repo(), branch, db).await?,
            None => None,
        };
        let agent = worktree.agent().cloned();
        let wanted = NewAgent {
            parent: parent.as_ref(),
            prompt: Some(&notice),
            agent: agent.as_ref(),
        };
        if let Err(e) = worktree.want_agent(&wanted, Phase::Session, db).await {
            // Something else is starting an agent there: it is given them
            // when that agent stops.
            for thread in &mut given {
                thread.undeliver(db).await?;
            }
            return match e {
                WorktreeError::Busy { .. } => Ok(()),
                e => Err(e.into()),
            };
        }
        worktree.queue_set_up(Want::Agent, state).await?;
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
