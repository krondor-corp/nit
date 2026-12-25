//! A worker's threads: one line each, grouped by whose move it is.

use std::collections::HashMap;

use nit_api::threads::{Author, MessageInfo, Source, ThreadInfo, ThreadState};
use nit_api::worktrees::WorktreeInfo;

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState};
use ratatui::Frame;

use super::palette;
use super::tabs::{self, Tab};
use super::when::when;
use crate::tui::app::{App, Doing, Group, Tally, ThreadRow};

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let threads = app.threads();
    let worker = app.worker();
    let rows = app.thread_rows();
    // Each group's "on" column is as wide as its longest, and gone when
    // none of its threads is on anything to name.
    let mut widths: HashMap<Group, usize> = HashMap::new();
    for row in &rows {
        if let ThreadRow::Thread(t) = row {
            let width = widths.entry(Group::of(Doing::of(t, worker))).or_default();
            *width = (*width).max(on(t).chars().count()).min(ON_WIDTH);
        }
    }
    let mut items: Vec<ListItem> = rows
        .iter()
        .map(|row| match row {
            ThreadRow::Heading(group, n) => ListItem::new(heading(*group, *n, app.show_resolved)),
            ThreadRow::Thread(t) => {
                let doing = Doing::of(t, worker);
                ListItem::new(line(t, doing, widths[&Group::of(doing)]))
            }
        })
        .collect();
    if items.is_empty() {
        items.push(ListItem::new(Span::styled("  no threads", palette::DIM)));
    }
    let title = match app.worker() {
        Some(worker) => tabs::title(Some(worker), Tab::Threads),
        None => Line::raw(" no worker "),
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
    let selected = (!rows.is_empty()).then_some(app.threads_at);
    let mut state = ListState::default().with_selected(selected);
    frame.render_stateful_widget(list, area, &mut state);
}

/// A group's heading: `ready`, `working`, or `resolved · 4 ▸` (`▾` open).
fn heading(group: Group, n: usize, open: bool) -> Line<'static> {
    let text = match (group, open) {
        (Group::Resolved, false) => format!("resolved · {n} ▸"),
        (Group::Resolved, true) => format!("resolved · {n} ▾"),
        (group, _) => group.as_str().to_string(),
    };
    Line::styled(
        text,
        Style::new().add_modifier(Modifier::BOLD).fg(palette::DIM),
    )
}

/// Whose `message` is: `your message`, `agent's message`, `rev's
/// message`.
pub fn whose(message: &MessageInfo) -> String {
    match message.author {
        Author::You => "your message".to_string(),
        _ => format!("{}'s message", author(message)),
    }
}

/// Who said `message`: you, the agent, nit, a GitHub login, or a
/// name in Linear.
pub fn author(message: &MessageInfo) -> String {
    match (message.author, &message.author_name) {
        (Author::Github, Some(login)) => format!("@{login}"),
        (Author::Github, None) => "github".to_string(),
        (Author::Linear, Some(name)) => name.clone(),
        (Author::Linear, None) => "linear".to_string(),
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
        Source::Telegram => "Telegram · ",
        Source::Nit => "",
    };
    format!("{github}{}", on_code(thread))
}

fn on_code(thread: &ThreadInfo) -> String {
    match (&thread.path, thread.lines) {
        (Some(path), Some(l)) if l.start == l.end => format!("{path}:{}", l.start),
        (Some(path), Some(l)) => format!("{path}:{}-{}", l.start, l.end),
        (Some(path), None) => path.clone(),
        // On the worker as a whole: nothing to name.
        (None, _) => String::new(),
    }
}

/// What the agent is on, and how much waits where: `on it: task,
/// src/lib.rs:8 · given 1 · queued 2 · ready 1`.
fn summary(threads: &[&ThreadInfo], worker: Option<&WorktreeInfo>) -> Line<'static> {
    let tally = Tally::of(threads, worker, on);
    let mut spans = vec![Span::raw(" ")];
    if tally.on.is_empty() {
        spans.push(Span::styled("on nothing", palette::DIM));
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
        (tally.ready, "ready", Doing::Answered),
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

/// The widest the "on" column gets.
pub const ON_WIDTH: usize = 30;

/// A thread's row, its "on" column `width` wide (none at 0).
pub fn line(thread: &ThreadInfo, doing: Doing, width: usize) -> Line<'_> {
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
        // Under ready, the heading says it: the label would repeat it.
        match Group::of(doing) {
            Group::Ready => Span::styled("● ", palette::doing(doing)),
            _ => Span::styled(format!("● {:<10}", doing.as_str()), palette::doing(doing)),
        },
        match width {
            0 => Span::raw(""),
            _ => Span::styled(format!("{:<width$.width$}  ", on(thread)), palette::DIM),
        },
        Span::styled(format!("{who}: "), palette::DIM),
        Span::styled(said.to_string(), text),
        Span::styled(format!("  {}", when(&thread.updated_at)), palette::DIM),
    ])
}
