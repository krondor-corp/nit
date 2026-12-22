//! [`Timeline`] — what a worker's agent did and what was said to and by
//! it, in the order it happened: one conversation.
//!
//! A turn, from a prompt to the agent's stop, is a group. A tool call is
//! one line in it, its start and its end the same step; those under way
//! come last. A thread's messages fall in by when they were said.

use std::collections::BTreeMap;

use nit_api::threads::{Author, MessageInfo, ThreadInfo};
use nit_api::workers::{StepInfo, StepKind, StepStatus};
use nit_api::worktrees::{Activity, WorktreeInfo, WorktreeState};

use crate::step::{Mark, Shown};

/// A worker's steps, as far back as they have been read, kept current
/// with those heard on the stream. Reads and what is heard may come in
/// any order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Timeline {
    /// By `seq`.
    steps: BTreeMap<i64, StepInfo>,
    /// Whether the newest have been read, and not only heard of.
    read: bool,
    /// Whether there may be steps before the first.
    earlier: bool,
}

/// A part of the timeline, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry<'a> {
    Turn(Turn<'a>),
    /// Something between turns.
    Between(Item<'a>),
}

/// What an agent did from a prompt until it stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Turn<'a> {
    /// What began it; none for an agent nit kept going at its stop, or
    /// one whose prompt is further back than was read.
    pub prompt: Option<&'a StepInfo>,
    pub items: Vec<Item<'a>>,
    pub stopped: Option<&'a StepInfo>,
    /// Whether it is still going.
    pub live: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item<'a> {
    Step(&'a StepInfo),
    Message {
        thread: &'a ThreadInfo,
        message: &'a MessageInfo,
    },
}

impl Timeline {
    /// A step heard on the stream. One that has ended is never put back
    /// to running by older news of it.
    pub fn hear(&mut self, step: StepInfo) {
        let running = |step: &StepInfo| step.step.status == Some(StepStatus::Running);
        match self.steps.get(&step.seq) {
            Some(known) if running(&step) && !running(known) => {}
            _ => {
                self.steps.insert(step.seq, step);
            }
        }
    }

    /// The newest steps, read: at most `limit` were asked for.
    pub fn newest(&mut self, steps: Vec<StepInfo>, limit: u32) {
        let full = steps.len() >= limit as usize;
        // So much was missed that what is between is not known: start
        // again from these.
        let apart = match (self.steps.keys().next_back(), steps.first()) {
            (Some(last), Some(first)) => full && first.seq > *last,
            _ => false,
        };
        if apart {
            self.steps.clear();
        }
        if apart || !self.read {
            self.earlier = full;
        }
        self.read = true;
        steps.into_iter().for_each(|step| self.hear(step));
    }

    /// The steps before the [`first`](Self::first), read: at most `limit`
    /// were asked for.
    pub fn before(&mut self, steps: Vec<StepInfo>, limit: u32) {
        self.earlier = steps.len() >= limit as usize;
        steps.into_iter().for_each(|step| self.hear(step));
    }

    /// The first step there is here, by `seq`.
    pub fn first(&self) -> Option<i64> {
        self.steps.keys().next().copied()
    }

    /// Whether there may be steps before the first.
    pub fn has_earlier(&self) -> bool {
        self.earlier
    }

    /// The whole of it: the steps, with the messages of `threads` (the
    /// worker's) among them. `worker` is as it is now; none once its
    /// worktree is gone. A message from before the first step is left out
    /// while there are earlier steps to read, and one held in a review
    /// until it is sent.
    pub fn entries<'a>(
        &'a self,
        threads: impl IntoIterator<Item = &'a ThreadInfo>,
        worker: Option<&WorktreeInfo>,
    ) -> Vec<Entry<'a>> {
        let mut said: Vec<(&ThreadInfo, &MessageInfo)> = threads
            .into_iter()
            .filter(|thread| !thread.held)
            .flat_map(|thread| thread.messages.iter().map(move |message| (thread, message)))
            .collect();
        said.sort_by(|(_, a), (_, b)| a.created_at.cmp(&b.created_at));
        if let (true, Some(first)) = (self.earlier, self.steps.values().next()) {
            said.retain(|(_, message)| message.created_at >= first.at);
        }
        let mut said = said.into_iter().peekable();
        let mut building = Building::default();
        for step in self.steps.values() {
            while let Some((thread, message)) =
                said.next_if(|(_, message)| comes_before(message, step))
            {
                building.item(Item::Message { thread, message });
            }
            building.step(step);
        }
        for (thread, message) in said {
            building.item(Item::Message { thread, message });
        }
        building.finish(worker.is_some_and(in_a_turn))
    }
}

/// Whether `message` was said before `step`. Times are to the second:
/// within one, what an agent says comes after the tool call it said it
/// with, and what anyone else says before what the agent then did.
fn comes_before(message: &MessageInfo, step: &StepInfo) -> bool {
    let by_call = message.author == Author::Agent && step.step.kind == StepKind::Tool;
    match by_call {
        true => message.created_at < step.at,
        false => message.created_at <= step.at,
    }
}

/// Whether `worker`'s agent is in a turn: working, or stopped in it on a
/// question.
fn in_a_turn(worker: &WorktreeInfo) -> bool {
    worker.state == WorktreeState::Running
        && matches!(worker.activity, Some(Activity::Working | Activity::Waiting))
}

/// The entries so far. An open turn takes whatever comes until the agent
/// stops or is prompted again.
#[derive(Default)]
struct Building<'a> {
    entries: Vec<Entry<'a>>,
    open: Option<Turn<'a>>,
}

impl<'a> Building<'a> {
    fn begin(&mut self, prompt: Option<&'a StepInfo>) -> &mut Turn<'a> {
        self.close();
        self.open.insert(Turn {
            prompt,
            items: Vec::new(),
            stopped: None,
            live: false,
        })
    }

    fn close(&mut self) {
        self.entries.extend(self.open.take().map(Entry::Turn));
    }

    fn item(&mut self, item: Item<'a>) {
        match &mut self.open {
            Some(turn) => turn.items.push(item),
            None => self.entries.push(Entry::Between(item)),
        }
    }

    fn step(&mut self, step: &'a StepInfo) {
        match step.step.kind {
            StepKind::Prompt => {
                self.begin(Some(step));
            }
            // Kept going at its stop, an agent works on with no prompt.
            StepKind::Tool if self.open.is_none() => self.begin(None).items.push(Item::Step(step)),
            // The last of what it said may be read after it stopped: that is
            // no new turn.
            StepKind::Tool | StepKind::Said | StepKind::Waiting | StepKind::Compacted => {
                self.item(Item::Step(step));
            }
            StepKind::Stopped => {
                if let Some(turn) = &mut self.open {
                    turn.stopped = Some(step);
                    self.close();
                }
            }
        }
    }

    /// All of them; a turn still open is `live` while the agent is in one.
    fn finish(mut self, live: bool) -> Vec<Entry<'a>> {
        if let Some(turn) = &mut self.open {
            turn.live = live;
            // What is under way is last, whatever ended or was said since
            // it began. (The sort keeps the order otherwise.)
            turn.items.sort_by_key(
                |item| matches!(item, Item::Step(step) if step.mark(live) == Mark::Running),
            );
        }
        self.close();
        self.entries
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{json, Value};

    use super::*;

    /// A step `seq` at that second.
    fn step(seq: i64, fields: Value) -> StepInfo {
        let mut step = json!({ "seq": seq, "at": at(seq) });
        step.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        serde_json::from_value(step).unwrap()
    }

    fn at(second: i64) -> String {
        format!("2026-12-22T10:00:{second:02}Z")
    }

    fn prompt(seq: i64, text: &str) -> StepInfo {
        step(seq, json!({ "kind": "prompt", "subject": text }))
    }

    fn bash(seq: i64, command: &str, status: &str) -> StepInfo {
        step(
            seq,
            json!({ "kind": "tool", "tool": "Bash", "subject": command, "status": status }),
        )
    }

    fn stopped(seq: i64) -> StepInfo {
        step(seq, json!({ "kind": "stopped" }))
    }

    /// A thread of messages: who, what, and at which second.
    fn thread(messages: &[(&str, &str, i64)]) -> ThreadInfo {
        let messages: Vec<Value> = messages
            .iter()
            .map(|(who, body, second)| {
                json!({ "author": who, "body": body, "created_at": at(*second) })
            })
            .collect();
        serde_json::from_value(json!({
            "id": "t", "repo": "app", "branch": "a", "state": "pending", "unread": false,
            "messages": messages, "created_at": "", "updated_at": "",
        }))
        .unwrap()
    }

    fn worker(activity: &str) -> WorktreeInfo {
        serde_json::from_value(json!({
            "id": "w", "repo": "app", "branch": "a", "state": "running", "activity": activity,
            "created_at": "", "updated_at": "",
        }))
        .unwrap()
    }

    fn timeline(steps: &[StepInfo]) -> Timeline {
        let mut timeline = Timeline::default();
        timeline.newest(steps.to_vec(), 500);
        timeline
    }

    /// The timeline as lines: what is in a turn indented under it.
    fn read(timeline: &Timeline, threads: &[ThreadInfo], activity: &str) -> Vec<String> {
        let line = |item: &Item, live: bool| match item {
            Item::Step(step) => format!("{} {}", step.mark(live).glyph(), step.words()),
            Item::Message { message, .. } => format!("{}: {}", message.author, message.body),
        };
        let mut lines = Vec::new();
        for entry in timeline.entries(threads, Some(&worker(activity))) {
            match entry {
                Entry::Between(item) => lines.push(line(&item, false)),
                Entry::Turn(turn) => {
                    lines.push(turn.prompt.map_or("(kept going)".into(), |p| p.words()));
                    for item in &turn.items {
                        lines.push(format!("  {}", line(item, turn.live)));
                    }
                    if turn.stopped.is_some() {
                        lines.push("  stopped".into());
                    }
                }
            }
        }
        lines
    }

    #[test]
    fn it_reads_as_one_conversation_each_turn_with_what_was_done_and_said_in_it() {
        let timeline = timeline(&[
            prompt(1, "fix it"),
            bash(3, "make check", "ok"),
            bash(5, "cargo test", "failed"),
            step(
                7,
                json!({ "kind": "tool", "tool": "mcp__nit__thread_say", "status": "ok" }),
            ),
            stopped(9),
            prompt(12, "and the docs"),
            bash(13, "grep docs", "running"),
        ]);
        let threads = [thread(&[
            ("you", "fix it", 0),
            ("you", "and the docs", 4),
            ("agent", "fixed", 7),
            ("you", "thanks", 10),
        ])];
        assert_eq!(
            read(&timeline, &threads, "working"),
            [
                "you: fix it",
                "prompt: fix it",
                "  ✓ Bash make check",
                "  you: and the docs",
                "  ✗ Bash cargo test",
                "  ✓ mcp__nit__thread_say",
                "  agent: fixed",
                "  stopped",
                "you: thanks",
                "prompt: and the docs",
                "  … Bash grep docs",
            ]
        );
    }

    #[test]
    fn what_is_under_way_is_last_and_is_not_once_the_agent_is_out_of_its_turn() {
        let timeline = timeline(&[
            prompt(1, "go"),
            bash(2, "sleep 60", "running"),
            bash(3, "ls", "ok"),
        ]);
        assert_eq!(
            read(&timeline, &[], "working"),
            ["prompt: go", "  ✓ Bash ls", "  … Bash sleep 60"]
        );
        // Interrupted: no hook says so, and the call never ends.
        assert_eq!(
            read(&timeline, &[], "idle"),
            ["prompt: go", "  - Bash sleep 60", "  ✓ Bash ls"]
        );
    }

    #[test]
    fn an_agent_kept_going_at_its_stop_works_on_in_a_turn_with_no_prompt() {
        let timeline = timeline(&[prompt(1, "go"), stopped(2), bash(3, "ls", "ok"), stopped(4)]);
        assert_eq!(
            read(&timeline, &[], "idle"),
            [
                "prompt: go",
                "  stopped",
                "(kept going)",
                "  ✓ Bash ls",
                "  stopped"
            ]
        );
    }

    #[test]
    fn what_the_agent_says_is_in_its_turn_or_after_it_when_read_late() {
        let says = |seq, text: &str| step(seq, json!({ "kind": "said", "subject": text }));
        let timeline = timeline(&[
            prompt(1, "go"),
            says(2, "I'll look first."),
            bash(3, "ls", "ok"),
            stopped(4),
            says(5, "Done."),
            prompt(6, "more"),
        ]);
        assert_eq!(
            read(&timeline, &[], "idle"),
            [
                "prompt: go",
                "  · says: I'll look first.",
                "  ✓ Bash ls",
                "  stopped",
                "· says: Done.",
                "prompt: more"
            ]
        );
    }

    #[test]
    fn a_step_heard_ending_stays_ended_whatever_an_older_read_says() {
        let mut timeline = Timeline::default();
        timeline.hear(bash(2, "ls", "ok"));
        timeline.newest(vec![prompt(1, "go"), bash(2, "ls", "running")], 500);
        assert_eq!(
            read(&timeline, &[], "working"),
            ["prompt: go", "  ✓ Bash ls"]
        );
        assert!(!timeline.has_earlier());
    }

    #[test]
    fn messages_from_before_what_was_read_come_with_the_earlier_steps() {
        let threads = [thread(&[("you", "first", 1), ("you", "later", 6)])];
        let mut timeline = Timeline::default();
        // Heard before the first read: that read still says there is more.
        timeline.hear(bash(8, "ls", "ok"));
        timeline.newest(vec![prompt(5, "go"), bash(7, "pwd", "ok")], 2);
        assert!(timeline.has_earlier());
        assert_eq!(timeline.first(), Some(5));
        assert_eq!(read(&timeline, &threads, "idle")[1], "  you: later");
        timeline.before(vec![prompt(2, "before")], 2);
        assert!(!timeline.has_earlier());
        assert_eq!(read(&timeline, &threads, "idle")[0], "you: first");
    }

    #[test]
    fn a_read_too_far_past_what_is_known_starts_again_rather_than_hide_a_gap() {
        let mut timeline = timeline(&[prompt(1, "old")]);
        timeline.newest(vec![bash(30, "a", "ok"), bash(31, "b", "ok")], 2);
        assert_eq!(timeline.first(), Some(30));
        assert!(timeline.has_earlier());
    }

    #[test]
    fn what_is_held_in_a_review_is_not_said_yet() {
        let mut held = thread(&[("you", "rename it", 1)]);
        held.held = true;
        assert!(read(&timeline(&[]), &[held], "idle").is_empty());
    }
}
