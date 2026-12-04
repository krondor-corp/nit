//! The top line: the repo (`p` picks another), the worker the TUI is in,
//! and what waits in other repos.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;
use ratatui::Frame;

use super::palette;
use crate::tui::app::{App, Page};

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let mut spans = vec![
        Span::styled(
            format!(" {} ▾", app.repo.as_deref().unwrap_or("nit")),
            Style::new().add_modifier(Modifier::BOLD),
        ),
        Span::styled(" p", palette::DIM),
    ];
    let in_worker = !matches!(app.page, Page::Workers);
    if let (true, Some(worker)) = (in_worker, app.worker()) {
        spans.push(Span::styled("  ›  ", palette::DIM));
        spans.push(Span::raw(worker.branch.clone()));
    }
    if let Some(repo) = &app.repo {
        let inbox = &app.feed.inbox;
        let elsewhere = inbox.threads.iter().filter(|t| t.repo != *repo).count()
            + inbox.stopped.iter().filter(|w| w.repo != *repo).count();
        if elsewhere > 0 {
            spans.push(Span::styled(
                format!("   ● {elsewhere} in other repos"),
                palette::WAITING,
            ));
        }
    }
    frame.render_widget(Paragraph::new(Line::from(spans)), area);
}
