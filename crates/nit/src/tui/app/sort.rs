//! [`Sort`] — the order a worker's threads are listed in.

use std::fmt;

use nit_api::threads::{ThreadInfo, ThreadState};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
    /// Whose move it is: yours (escalated, answered); then what the agent
    /// has read, has been given, and is queued for it; held in your
    /// review; then closed. The latest first within each.
    #[default]
    State,
    /// The latest first.
    Recent,
}

impl Sort {
    pub fn next(self) -> Self {
        match self {
            Sort::State => Sort::Recent,
            Sort::Recent => Sort::State,
        }
    }

    pub fn apply(self, threads: &mut [&ThreadInfo]) {
        threads.sort_by(|a, b| {
            let latest = b.updated_at.cmp(&a.updated_at);
            match self {
                Sort::State => rank(a).cmp(&rank(b)).then(latest),
                Sort::Recent => latest,
            }
        });
    }
}

/// How soon a thread wants you, then how near the agent is to it.
fn rank(thread: &ThreadInfo) -> u8 {
    match thread.state {
        ThreadState::Escalated => 0,
        ThreadState::Answered => 1,
        ThreadState::Delivered if thread.agent_read_at.is_some() => 2,
        ThreadState::Delivered => 3,
        ThreadState::Pending if !thread.held => 4,
        ThreadState::Pending => 5,
        ThreadState::Resolved => 6,
        ThreadState::Ignored => 7,
    }
}

impl fmt::Display for Sort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Sort::State => "by state",
            Sort::Recent => "most recent first",
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn thread(id: &str, state: &str, at: &str) -> ThreadInfo {
        serde_json::from_value(json!({
            "id": id, "repo": "app", "branch": "a", "state": state, "unread": false,
            "messages": [], "created_at": at, "updated_at": at,
        }))
        .unwrap()
    }

    #[test]
    fn by_state_what_waits_on_you_comes_first_and_closed_last() {
        let threads = [
            thread("done", "resolved", "4"),
            thread("theirs", "delivered", "3"),
            thread("old", "answered", "1"),
            thread("new", "answered", "2"),
            thread("stuck", "escalated", "0"),
        ];
        let mut shown: Vec<&ThreadInfo> = threads.iter().collect();
        Sort::State.apply(&mut shown);
        let ids: Vec<&str> = shown.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(ids, ["stuck", "new", "old", "theirs", "done"]);
        Sort::Recent.apply(&mut shown);
        assert_eq!(shown[0].id, "done");
    }
}
