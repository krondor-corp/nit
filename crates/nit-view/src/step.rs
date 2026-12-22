//! [`Shown`] — a step in one line: `✓ Bash make check`.

use nit_api::workers::{StepInfo, StepKind, StepStatus};

/// How a step stands, as its line opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// A tool call under way.
    Running,
    Ok,
    Failed,
    /// A tool call whose end was never heard, and which is not under way:
    /// its turn was interrupted, or its session ended.
    Unfinished,
    /// Not a tool call.
    Note,
}

impl Mark {
    pub const fn glyph(self) -> &'static str {
        match self {
            Mark::Running => "…",
            Mark::Ok => "✓",
            Mark::Failed => "✗",
            Mark::Unfinished => "-",
            Mark::Note => "·",
        }
    }
}

/// How a step reads in one line.
pub trait Shown {
    /// How it stands; `live`, whether its turn is still going.
    fn mark(&self, live: bool) -> Mark;
    /// What it was: `Bash make check`, `waiting on you: …`.
    fn words(&self) -> String;
}

impl Shown for StepInfo {
    fn mark(&self, live: bool) -> Mark {
        match (self.step.kind, self.step.status) {
            (StepKind::Tool, Some(StepStatus::Failed)) => Mark::Failed,
            (StepKind::Tool, Some(StepStatus::Running)) if live => Mark::Running,
            (StepKind::Tool, Some(StepStatus::Running)) => Mark::Unfinished,
            (StepKind::Tool, _) => Mark::Ok,
            _ => Mark::Note,
        }
    }

    fn words(&self) -> String {
        let subject = self.step.subject.as_deref();
        let with = |what: &str, between: &str| match subject {
            Some(subject) => format!("{what}{between}{subject}"),
            None => what.to_string(),
        };
        match self.step.kind {
            StepKind::Prompt => with("prompt", ": "),
            StepKind::Tool => with(self.step.tool.as_deref().unwrap_or("a tool"), " "),
            StepKind::Said => with("says", ": "),
            StepKind::Stopped => "stopped".to_string(),
            StepKind::Waiting => with("waiting on you", ": "),
            StepKind::Compacted => "compacted its conversation".to_string(),
        }
    }
}
