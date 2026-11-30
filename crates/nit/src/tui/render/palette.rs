//! The TUI's colours, in one place.

use nit_api::threads::ThreadState;
use nit_api::worktrees::WorktreeState;
use ratatui::style::Color;

use crate::tui::app::Doing;

pub const ADDED_BG: Color = Color::Rgb(18, 48, 28);
pub const REMOVED_BG: Color = Color::Rgb(58, 20, 26);
pub const FILE_BG: Color = Color::Rgb(36, 40, 52);
pub const SELECTED_BG: Color = Color::Rgb(44, 52, 96);
pub const CURSOR_BG: Color = Color::Rgb(70, 78, 120);
pub const DIM: Color = Color::DarkGray;
pub const HUNK: Color = Color::Cyan;
pub const FOCUSED: Color = Color::LightBlue;
pub const FAILED: Color = Color::LightRed;
/// Something with you, or that would start by itself.
pub const WAITING: Color = Color::LightGreen;

/// A thread's colour, by whose move it is.
pub fn thread(state: ThreadState) -> Color {
    match state {
        // With nit or the agent.
        ThreadState::Pending | ThreadState::Delivered => Color::Yellow,
        // With you.
        ThreadState::Answered => Color::LightGreen,
        ThreadState::Escalated => Color::LightRed,
        // Done.
        ThreadState::Resolved | ThreadState::Ignored => Color::DarkGray,
    }
}

/// Where a thread is, by whose move it is: yours, being worked on, with
/// the agent or nit, or done.
pub fn doing(doing: Doing) -> Color {
    match doing {
        Doing::Answered => Color::LightGreen,
        Doing::Escalated => Color::LightRed,
        Doing::OnIt => Color::LightCyan,
        Doing::Given | Doing::Read | Doing::Queued => Color::Yellow,
        Doing::Held => Color::LightBlue,
        Doing::Resolved | Doing::Ignored => Color::DarkGray,
    }
}

pub fn worker(state: WorktreeState) -> Color {
    match state {
        WorktreeState::Running => Color::LightGreen,
        WorktreeState::Starting | WorktreeState::Ready => Color::Yellow,
        WorktreeState::Failed => Color::LightRed,
        WorktreeState::Exited => Color::DarkGray,
    }
}
