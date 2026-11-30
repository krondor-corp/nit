//! [`Conversation`] — a thread as you read it: its messages in order, and
//! under each what changed in the worktree by the time it was said.
//!
//! Every message keeps a snapshot of the worktree as it was said. What
//! changed by a message is the diff from the one before it (or, for the
//! first, from the base: the code you were looking at); after the last
//! comes what changed since, up to now.

use nit_api::threads::ThreadInfo;
use nit_api::worktrees::{WorktreeDiff, WorktreeSnapshot};

use crate::cli::client::Client;
use crate::tui::diff::Diff;

/// What changed between two snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Step {
    /// The earlier snapshot, or the base.
    pub from: String,
    pub to: String,
    /// Unified.
    pub diff: String,
    /// `src/lib.rs +1 -1`, or `no changes`.
    pub summary: String,
}

impl Step {
    fn new(from: String, to: String, diff: String) -> Self {
        let summary = Diff::parse(&diff).summary();
        Self {
            from,
            to,
            diff,
            summary,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    pub thread: String,
    /// The cursor: a message, or one past the last for "now".
    pub at: usize,
    /// What changed by each message. None for one with no snapshot (said
    /// by nit, or before messages had them) or whose diff can't be read.
    pub steps: Vec<Option<Step>>,
    /// What changed since the last message with a snapshot, up to now.
    pub now: Option<Step>,
}

impl Conversation {
    /// Read `thread`'s steps from the daemon. One that can't be read (its
    /// worktree is gone) is shown as unknown, never stops the rest.
    pub fn load(client: &Client, thread: &ThreadInfo) -> Self {
        let mut steps = Vec::new();
        let mut before: Option<String> = None;
        for message in &thread.messages {
            let Some(to) = message.snapshot.clone() else {
                steps.push(None);
                continue;
            };
            let read = client.call(&WorktreeDiff {
                repo: thread.repo.clone(),
                branch: thread.branch.clone(),
                from: before.clone(),
                to: to.clone(),
            });
            steps.push(
                read.ok()
                    .map(|out| Step::new(out.from, to.clone(), out.diff)),
            );
            before = Some(to);
        }
        let now = before.and_then(|last| {
            let read = client.call(&WorktreeSnapshot {
                repo: thread.repo.clone(),
                branch: thread.branch.clone(),
                since: Some(last.clone()),
            });
            read.ok().map(|out| Step::new(last, out.snapshot, out.diff))
        });
        Self {
            thread: thread.id.clone(),
            at: thread.messages.len().saturating_sub(1),
            steps,
            now,
        }
    }

    /// How many places the cursor has: each message, then now.
    pub fn places(&self) -> usize {
        self.steps.len() + 1
    }

    pub fn move_by(&mut self, rows: isize) {
        self.at = self.at.saturating_add_signed(rows).min(self.places() - 1);
    }

    /// The step under the cursor: a message's, or since the last.
    pub fn step(&self) -> Option<&Step> {
        match self.steps.get(self.at) {
            Some(step) => step.as_ref(),
            None => self.now.as_ref(),
        }
    }

    /// Whether the cursor is on "now", past the last message.
    pub fn on_now(&self) -> bool {
        self.at >= self.steps.len()
    }
}
