//! Where a worker and each of its threads is, in the words the TUI uses
//! (`crates/nit/src/tui/app/doing.rs`, `group.rs`, `render/workers.rs`):
//! the two clients say the same thing. Kept apart until a crate both
//! clients use holds them.

use nit_api::threads::{ThreadInfo, ThreadState};
use nit_api::workers::{StepInfo, StepKind, StepStatus};
use nit_api::worktrees::{Activity, WorktreeInfo, WorktreeState};

/// Where a thread is, as you want to know it.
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
    /// Read and not answered, and its worker is not working.
    Read,
    /// Back with you.
    Answered,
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
            Doing::Resolved => "resolved",
            Doing::Ignored => "ignored",
        }
    }

    /// The CSS class its label is shown with.
    pub const fn tone(self) -> &'static str {
        match self {
            Doing::Answered => "tone-you",
            Doing::OnIt => "tone-busy",
            Doing::Held | Doing::Queued | Doing::Given | Doing::Read => "tone-wait",
            Doing::Resolved | Doing::Ignored => "tone-done",
        }
    }
}

/// Whose move it is: the groups a worker's threads are listed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    /// Back with you.
    Ready,
    /// With the agent.
    Working,
    Resolved,
}

impl Group {
    pub const ALL: [Group; 3] = [Group::Ready, Group::Working, Group::Resolved];

    pub fn of(doing: Doing) -> Self {
        match doing {
            Doing::Answered => Group::Ready,
            Doing::Resolved | Doing::Ignored => Group::Resolved,
            Doing::Held | Doing::Queued | Doing::Given | Doing::OnIt | Doing::Read => {
                Group::Working
            }
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Group::Ready => "ready for you",
            Group::Working => "with the agent",
            Group::Resolved => "resolved",
        }
    }
}

/// A worker's state, in words, and the CSS class it is shown with; for
/// a working agent, its latest step: `Bash make check · 40s`.
pub fn worker(worker: &WorktreeInfo) -> (String, &'static str) {
    match (worker.state, worker.activity) {
        (WorktreeState::Running, Some(Activity::Working)) => {
            let doing = worker
                .step
                .as_ref()
                .and_then(|step| step_words(step, js_sys::Date::now()));
            (doing.unwrap_or_else(|| "working".into()), "tone-busy")
        }
        (WorktreeState::Running, Some(Activity::Waiting)) => ("waiting on you".into(), "tone-you"),
        (WorktreeState::Running, _) => ("idle".into(), "tone-wait"),
        (WorktreeState::Failed, _) => ("failed".into(), "tone-bad"),
        (state, _) => (state.to_string(), "tone-done"),
    }
}

/// What a working agent's latest step says it is doing (as the TUI's
/// `render/workers.rs` says it), `now` in milliseconds since the epoch.
fn step_words(step: &StepInfo, now_ms: f64) -> Option<String> {
    let reported = &step.step;
    match reported.kind {
        StepKind::Tool => {
            let mut words = reported.tool.clone().unwrap_or_else(|| "a tool".into());
            if let Some(subject) = &reported.subject {
                words = format!("{words} {subject}");
            }
            match reported.status {
                Some(StepStatus::Running) => {
                    let at = js_sys::Date::parse(&step.at);
                    if at.is_nan() {
                        return Some(words);
                    }
                    let seconds = ((now_ms - at) / 1000.0).max(0.0) as u64;
                    Some(format!("{words} · {}", for_how_long(seconds)))
                }
                Some(StepStatus::Failed) => Some(format!("{words} · failed")),
                _ => Some(words),
            }
        }
        StepKind::Said => reported.subject.clone(),
        StepKind::Prompt => Some("thinking".into()),
        StepKind::Compacted => Some("compacting".into()),
        StepKind::Stopped | StepKind::Waiting => None,
    }
}

/// `40s`, `3m`, `2h`.
fn for_how_long(seconds: u64) -> String {
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m", seconds / 60),
        _ => format!("{}h", seconds / 3600),
    }
}

/// A thread's title: the file and lines it is on, else what it is.
pub fn title(thread: &ThreadInfo) -> String {
    match (&thread.path, thread.lines) {
        (Some(path), Some(lines)) if lines.start == lines.end => format!("{path}:{}", lines.start),
        (Some(path), Some(lines)) => format!("{path}:{}-{}", lines.start, lines.end),
        (Some(path), None) => path.clone(),
        (None, _) if thread.task => "the task".into(),
        (None, _) => "the worker".into(),
    }
}

/// What was said last in a thread, its first line: for a list.
pub fn gist(thread: &ThreadInfo) -> String {
    let first = thread
        .messages
        .last()
        .map(|message| message.body.as_str())
        .unwrap_or_default()
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or_default()
        .trim();
    let mut gist: String = first.chars().take(120).collect();
    if first.chars().count() > 120 {
        gist.push('…');
    }
    gist
}
