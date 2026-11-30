//! [`Doing`] — where a thread is, as you want to know it: held in your
//! review, queued for the agent, given to it, being worked on, or back
//! with you. From the thread's state, whether the agent has read it,
//! and what its worker is doing.

use std::fmt;

use nit_api::threads::{ThreadInfo, ThreadState};
use nit_api::worktrees::{Activity, WorktreeInfo};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doing {
    /// In a review you have not sent.
    Held,
    /// Due to be given to the agent: at its next stop, or now if idle.
    Queued,
    /// Given to the agent, which has not read it yet.
    Given,
    /// Read, not answered, and its worker is working: what it is on.
    OnIt,
    /// Read and not answered, and its worker is not working: it will be
    /// held at its stop until it answers.
    Read,
    /// Back with you.
    Answered,
    Escalated,
    Resolved,
    Ignored,
}

impl Doing {
    pub fn of(thread: &ThreadInfo, worker: Option<&WorktreeInfo>) -> Self {
        let working = worker.is_some_and(|w| w.activity == Some(Activity::Working));
        match thread.state {
            ThreadState::Pending if thread.held => Doing::Held,
            ThreadState::Pending => Doing::Queued,
            ThreadState::Delivered => match (thread.agent_read_at.is_some(), working) {
                (false, _) => Doing::Given,
                (true, true) => Doing::OnIt,
                (true, false) => Doing::Read,
            },
            ThreadState::Answered => Doing::Answered,
            ThreadState::Escalated => Doing::Escalated,
            ThreadState::Resolved => Doing::Resolved,
            ThreadState::Ignored => Doing::Ignored,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Doing::Held => "held",
            Doing::Queued => "queued",
            Doing::Given => "given",
            Doing::OnIt => "on it",
            Doing::Read => "read",
            Doing::Answered => "answered",
            Doing::Escalated => "escalated",
            Doing::Resolved => "resolved",
            Doing::Ignored => "ignored",
        }
    }

    /// Whether it is with the agent: given, read, or being worked on.
    pub const fn with_agent(self) -> bool {
        matches!(self, Doing::Given | Doing::OnIt | Doing::Read)
    }
}

impl fmt::Display for Doing {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn thread(state: &str, read: bool, held: bool) -> ThreadInfo {
        let mut thread = json!({
            "id": "t", "repo": "app", "branch": "a", "state": state, "unread": false,
            "held": held, "messages": [], "created_at": "", "updated_at": "",
        });
        if read {
            thread["agent_read_at"] = json!("2026-11-30T10:00:00Z");
        }
        serde_json::from_value(thread).unwrap()
    }

    fn worker(activity: &str) -> WorktreeInfo {
        serde_json::from_value(json!({
            "id": "w", "repo": "app", "branch": "a", "state": "running",
            "activity": activity, "created_at": "", "updated_at": "",
        }))
        .unwrap()
    }

    #[test]
    fn a_thread_read_and_unanswered_is_what_a_working_agent_is_on() {
        let working = worker("working");
        let idle = worker("idle");
        assert_eq!(
            Doing::of(&thread("pending", false, true), Some(&working)),
            Doing::Held
        );
        assert_eq!(
            Doing::of(&thread("pending", false, false), Some(&working)),
            Doing::Queued
        );
        assert_eq!(
            Doing::of(&thread("delivered", false, false), Some(&working)),
            Doing::Given
        );
        assert_eq!(
            Doing::of(&thread("delivered", true, false), Some(&working)),
            Doing::OnIt
        );
        assert_eq!(
            Doing::of(&thread("delivered", true, false), Some(&idle)),
            Doing::Read
        );
        assert_eq!(
            Doing::of(&thread("answered", true, false), Some(&working)),
            Doing::Answered
        );
    }
}
