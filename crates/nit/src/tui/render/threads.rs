//! A worker's threads: one line each, sorted, with whose move it is.

use nit_api::threads::{Author, MessageInfo, Source, ThreadInfo, ThreadState};
use nit_api::worktrees::WorktreeInfo;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState};
use ratatui::Frame;

use super::palette;
use super::when::when;
use crate::tui::app::{App, Doing, Tally};

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let threads = app.threads();
    let worker = app.worker();
    let mut items: Vec<ListItem> = threads
        .iter()
        .map(|t| ListItem::new(line(t, Doing::of(t, worker))))
        .collect();
    if items.is_empty() {
        items.push(ListItem::new(Span::styled(
            "  no threads: c starts one on the worker, d shows its diff",
            palette::DIM,
        )));
    }
    let title = match app.worker() {
        Some(worker) => format!(" {} · threads {} (s) ", worker.branch, app.sort),
        None => " no worker ".to_string(),
    };
    let list = List::new(items)
        .block(
            Block::bordered()
                .title(title)
                .title_bottom(summary(&threads, worker))
                .border_style(Style::new().fg(palette::FOCUSED)),
        )
        .highlight_style(
            Style::new()
                .bg(palette::SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        );
    let selected = (!threads.is_empty()).then_some(app.threads_at);
    let mut state = ListState::default().with_selected(selected);
    frame.render_stateful_widget(list, area, &mut state);
}

/// Who said `message`: you, the agent, nit, or a GitHub login.
pub fn author(message: &MessageInfo) -> String {
    match (message.author, &message.author_name) {
        (Author::Github, Some(login)) => format!("@{login}"),
        (Author::Github, None) => "github".to_string(),
        (Author::You, _) => "you".to_string(),
        (Author::Agent, _) => "agent".to_string(),
        (Author::Nit, _) => "nit".to_string(),
    }
}

/// What a thread is on, briefly.
pub fn on(thread: &ThreadInfo) -> String {
    if thread.task {
        return "task".to_string();
    }
    let github = match thread.source {
        Source::Github => "PR · ",
        Source::Nit => "",
    };
    format!("{github}{}", on_code(thread))
}

fn on_code(thread: &ThreadInfo) -> String {
    match (&thread.path, thread.lines) {
        (Some(path), Some(l)) if l.start == l.end => format!("{path}:{}", l.start),
        (Some(path), Some(l)) => format!("{path}:{}-{}", l.start, l.end),
        (Some(path), None) => path.clone(),
        (None, _) => "the worker".to_string(),
    }
}

/// What the agent is on, and how much waits where: `on it: task,
/// src/lib.rs:8 · given 1 · queued 2 · yours 1`.
fn summary(threads: &[&ThreadInfo], worker: Option<&WorktreeInfo>) -> Line<'static> {
    let tally = Tally::of(threads, worker, on);
    let mut spans = vec![Span::raw(" ")];
    if tally.on.is_empty() {
        spans.push(Span::styled("on nothing of yours", palette::DIM));
    } else {
        spans.push(Span::styled(
            format!("on it: {}", tally.on.join(", ")),
            palette::doing(Doing::OnIt),
        ));
    }
    for (n, label, doing) in [
        (tally.given, "given", Doing::Given),
        (tally.queued, "queued", Doing::Queued),
        (tally.held, "held", Doing::Held),
        (tally.yours, "yours", Doing::Answered),
    ] {
        if n > 0 {
            spans.push(Span::styled(
                format!(" · {label} {n}"),
                palette::doing(doing),
            ));
        }
    }
    spans.push(Span::raw(" "));
    Line::from(spans)
}

fn line(thread: &ThreadInfo, doing: Doing) -> Line<'_> {
    let last = thread.messages.last();
    let who = last.map_or(String::new(), author);
    let said = last.and_then(|m| m.body.lines().next()).unwrap_or_default();
    let closed = matches!(thread.state, ThreadState::Resolved | ThreadState::Ignored);
    let text = match (thread.unread, closed) {
        (true, _) => Style::new().add_modifier(Modifier::BOLD),
        (false, true) => Style::new().fg(palette::DIM),
        (false, false) => Style::new(),
    };
    Line::from(vec![
        Span::styled(format!("● {:<10}", doing.as_str()), palette::doing(doing)),
        Span::styled(format!("{:<22} ", on(thread)), palette::DIM),
        Span::styled(format!("{who}: "), palette::DIM),
        Span::styled(said.to_string(), text),
        Span::styled(format!("  {}", when(&thread.updated_at)), palette::DIM),
    ])
}
