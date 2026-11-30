//! A diff, unified and coloured: the worker's, with a mark beside every
//! line a thread is on; or what changed by one message of a thread.

use nit_api::threads::{ThreadInfo, ThreadState};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use super::palette;
use super::when::when;
use crate::tui::app::{App, DiffOf, DiffView, Page};
use crate::tui::diff::{Change, Row, RowKind};

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let height = area.height.saturating_sub(2) as usize;
    app.diff_height = height;
    let title = title(app);
    let threads: Vec<ThreadInfo> = match (&app.page, app.worker()) {
        (Page::Diff(page), Some(worker)) if matches!(page.of, DiffOf::Worker) => {
            app.feed.threads_of(worker).cloned().collect()
        }
        _ => Vec::new(),
    };
    let Page::Diff(page) = &mut app.page else {
        return;
    };
    let view = &mut page.view;
    if view.cursor < view.top {
        view.top = view.cursor;
    } else if view.cursor >= view.top + height {
        view.top = view.cursor + 1 - height.max(1);
    }
    let view = &*view;
    let selection = view.mark.map(|_| view.selection());
    let mut lines: Vec<Line> = (view.top..view.rows().len().min(view.top + height))
        .map(|at| {
            let row = &view.rows()[at];
            let mut line = row_line(view, row, &view.coloured[at], &threads);
            if at == view.cursor {
                line.style = line.style.bg(palette::CURSOR_BG);
            } else if selection.as_ref().is_some_and(|s| s.contains(&at)) {
                line.style = line.style.bg(palette::SELECTED_BG);
            }
            line
        })
        .collect();
    if view.rows().is_empty() {
        lines.push(Line::styled("  no changes", palette::DIM));
    }
    let block = Block::bordered()
        .title(title)
        .border_style(Style::new().fg(palette::FOCUSED));
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn title(app: &App) -> String {
    let Page::Diff(page) = &app.page else {
        return String::new();
    };
    let view = &page.view;
    let short = |sha: &str| sha.chars().take(7).collect::<String>();
    match &page.of {
        DiffOf::Worker => {
            let worker = app.worker();
            let branch = worker.map_or("", |w| w.branch.as_str());
            let mut title = format!(
                " {branch} · {} → now · {} · snapshot {} ",
                view.from,
                view.diff.summary(),
                short(&view.snapshot)
            );
            let held = worker
                .and_then(|w| app.reviews.get(&w.id))
                .map(|r| r.threads.len());
            if let Some(held) = held {
                title.push_str(&format!("· reviewing, {held} held "));
            }
            title
        }
        DiffOf::Message(conversation) => {
            let said = app
                .feed
                .thread(&conversation.thread)
                .and_then(|thread| thread.messages.get(conversation.at));
            match said {
                Some(message) => format!(
                    " what changed by {}'s message, {} · {} ",
                    message.author,
                    when(&message.created_at),
                    view.diff.summary()
                ),
                None => format!(
                    " since the last message, up to now · {} ",
                    view.diff.summary()
                ),
            }
        }
    }
}

fn row_line<'a>(
    view: &DiffView,
    row: &Row,
    code: &[Span<'static>],
    threads: &[ThreadInfo],
) -> Line<'a> {
    let here: Vec<&ThreadInfo> = threads
        .iter()
        .filter(|thread| view.is_on(row, thread))
        .collect();
    let mark = match most_pressing(&here) {
        Some(state) => Span::styled("● ", palette::thread(state)),
        None => Span::raw("  "),
    };
    match &row.kind {
        RowKind::File { added, removed } => Line::from(vec![
            mark,
            Span::styled(
                format!("▾ {}", row.path.as_deref().unwrap_or_default()),
                Style::new().add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!("  +{added}"),
                palette::thread(ThreadState::Answered),
            ),
            Span::styled(format!(" -{removed}"), palette::FAILED),
        ])
        .style(Style::new().bg(palette::FILE_BG)),
        RowKind::Hunk(header) => Line::from(vec![
            mark,
            Span::styled(header.clone(), Style::new().fg(palette::HUNK)),
        ]),
        RowKind::Line(change) => {
            let number = |n: Option<u32>| match n {
                Some(n) => format!("{n:>4} "),
                None => "     ".to_string(),
            };
            let (sign, background) = match change {
                Change::Added => ("+", Some(palette::ADDED_BG)),
                Change::Removed => ("-", Some(palette::REMOVED_BG)),
                Change::Context => (" ", None),
            };
            let mut spans = vec![
                mark,
                Span::styled(number(row.old), palette::DIM),
                Span::styled(number(row.new), palette::DIM),
                Span::raw(format!("{sign} ")),
            ];
            spans.extend(code.iter().cloned());
            let line = Line::from(spans);
            match background {
                Some(bg) => line.style(Style::new().bg(bg)),
                None => line,
            }
        }
    }
}

/// Of the threads on a row, the state that most wants something: yours
/// to answer, then the agent's, then done.
fn most_pressing(threads: &[&ThreadInfo]) -> Option<ThreadState> {
    let rank = |state: ThreadState| match state {
        ThreadState::Escalated => 0,
        ThreadState::Answered => 1,
        ThreadState::Pending | ThreadState::Delivered => 2,
        ThreadState::Resolved | ThreadState::Ignored => 3,
    };
    threads.iter().map(|t| t.state).min_by_key(|s| rank(*s))
}
