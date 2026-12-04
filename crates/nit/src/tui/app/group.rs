//! A worker's threads as listed: grouped by whose move it is, the newest
//! first in each. **ready** (back with you: answered, escalated),
//! **working** (with the agent: on it, given, queued, held), and
//! **resolved** (resolved, ignored), hidden behind its count until it is
//! opened.

use nit_api::threads::ThreadInfo;
use nit_api::worktrees::WorktreeInfo;

use super::doing::Doing;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Ready,
    Working,
    Resolved,
}

impl Group {
    pub fn of(doing: Doing) -> Self {
        match doing {
            Doing::Answered | Doing::Escalated => Group::Ready,
            Doing::Resolved | Doing::Ignored => Group::Resolved,
            Doing::Held | Doing::Queued | Doing::Given | Doing::OnIt | Doing::Read => {
                Group::Working
            }
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Group::Ready => "ready",
            Group::Working => "working",
            Group::Resolved => "resolved",
        }
    }
}

/// A line of the list: a group's heading, or a thread in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Row<'a> {
    /// A group's heading, with how many threads it has.
    Heading(Group, usize),
    Thread(&'a ThreadInfo),
}

/// `threads` as listed, with resolved ones shown only when `open`. A group
/// with none is left out.
pub fn rows<'a>(
    threads: &[&'a ThreadInfo],
    worker: Option<&WorktreeInfo>,
    open: bool,
) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    for group in [Group::Ready, Group::Working, Group::Resolved] {
        let mut in_it: Vec<&ThreadInfo> = threads
            .iter()
            .copied()
            .filter(|t| Group::of(Doing::of(t, worker)) == group)
            .collect();
        if in_it.is_empty() {
            continue;
        }
        in_it.sort_by(|a, b| b.updated_at.cmp(&a.updated_at));
        rows.push(Row::Heading(group, in_it.len()));
        if group != Group::Resolved || open {
            rows.extend(in_it.into_iter().map(Row::Thread));
        }
    }
    rows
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

    fn ids(rows: &[Row]) -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                Row::Heading(group, n) => format!("{} {n}", group.as_str()),
                Row::Thread(t) => t.id.clone(),
            })
            .collect()
    }

    #[test]
    fn ready_then_working_then_resolved_hidden_until_opened_newest_first_in_each() {
        let threads = [
            thread("old", "answered", "1"),
            thread("new", "answered", "2"),
            thread("theirs", "pending", "3"),
            thread("done", "resolved", "4"),
            thread("dropped", "ignored", "5"),
        ];
        let all: Vec<&ThreadInfo> = threads.iter().collect();
        assert_eq!(
            ids(&rows(&all, None, false)),
            ["ready 2", "new", "old", "working 1", "theirs", "resolved 2"]
        );
        assert_eq!(
            ids(&rows(&all, None, true))[5..],
            ["resolved 2", "dropped", "done"]
        );
        // A group with nothing in it isn't there.
        assert_eq!(ids(&rows(&all[2..3], None, false)), ["working 1", "theirs"]);
    }
}
