//! [`StepsPage`] — a worker's steps tab: its timeline, a line each, the
//! newest last.

use nit_api::threads::{MessageInfo, ThreadInfo};
use nit_api::workers::StepInfo;
use nit_api::worktrees::WorktreeInfo;
use nit_view::{Entry, Item, Timeline};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StepsPage {
    pub timeline: Timeline,
    /// The cursor, in [`StepsPage::rows`]. On the last, it follows along.
    pub at: usize,
}

/// A line of the tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepRow<'a> {
    /// There are earlier steps: `enter` reads them.
    Earlier,
    /// A turn begins: with what the agent was told, or kept going by nit
    /// at its stop.
    Turn(Option<&'a StepInfo>),
    /// `live`: its turn is still going.
    Step { step: &'a StepInfo, live: bool },
    Message {
        thread: &'a ThreadInfo,
        message: &'a MessageInfo,
    },
}

impl StepsPage {
    /// The timeline as listed, with the messages of `threads` in it.
    pub fn rows<'a>(
        &'a self,
        threads: &[&'a ThreadInfo],
        worker: Option<&WorktreeInfo>,
    ) -> Vec<StepRow<'a>> {
        let row = |item: Item<'a>, live: bool| match item {
            Item::Step(step) => StepRow::Step { step, live },
            Item::Message { thread, message } => StepRow::Message { thread, message },
        };
        let mut rows = Vec::new();
        if self.timeline.has_earlier() {
            rows.push(StepRow::Earlier);
        }
        for entry in self.timeline.entries(threads.iter().copied(), worker) {
            match entry {
                Entry::Between(item) => rows.push(row(item, false)),
                Entry::Turn(turn) => {
                    rows.push(StepRow::Turn(turn.prompt));
                    rows.extend(turn.items.iter().map(|item| row(*item, turn.live)));
                    rows.extend(turn.stopped.map(|step| StepRow::Step { step, live: false }));
                }
            }
        }
        rows
    }
}
