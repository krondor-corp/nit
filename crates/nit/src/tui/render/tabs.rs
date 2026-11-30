//! The top line: the repo, its workers as tabs (in the order they were
//! started, numbered for `1`-`9`), and what waits in other repos.

use nit_api::threads::ThreadState;
use nit_api::worktrees::WorktreeState;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use super::palette;
use crate::tui::app::App;

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let mut spans = vec![
        Span::styled(
            format!(" {} ▾", app.repo.as_deref().unwrap_or("nit")),
            Style::new().add_modifier(Modifier::BOLD),
        ),
        Span::styled(" p ", palette::DIM),
    ];
    for (at, worker) in app.workers().iter().enumerate() {
        let on = app.worker.as_ref() == Some(&worker.id);
        let waiting = app
            .feed
            .threads_of(worker)
            .filter(|t| matches!(t.state, ThreadState::Answered | ThreadState::Escalated))
            .count();
        let style = match (on, worker.state) {
            (true, _) => Style::new()
                .bg(palette::SELECTED_BG)
                .add_modifier(Modifier::BOLD),
            (false, WorktreeState::Exited | WorktreeState::Failed) => Style::new().fg(palette::DIM),
            (false, _) => Style::new(),
        };
        spans.push(Span::styled("│ ", palette::DIM));
        spans.push(Span::styled("●", palette::worker(worker.state)));
        spans.push(Span::styled(
            format!(" {} {} ", at + 1, worker.branch),
            style,
        ));
        if waiting > 0 {
            spans.push(Span::styled(format!("●{waiting} "), palette::WAITING));
        }
    }
    if app.workers().is_empty() {
        spans.push(Span::styled("│ no workers: S starts one", palette::DIM));
    }
    if let Some(repo) = &app.repo {
        let inbox = &app.feed.inbox;
        let elsewhere = inbox.threads.iter().filter(|t| t.repo != *repo).count()
            + inbox.stopped.iter().filter(|w| w.repo != *repo).count();
        if elsewhere > 0 {
            spans.push(Span::styled(
                format!("   ● {elsewhere} in other repos (p)"),
                palette::WAITING,
            ));
        }
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}
