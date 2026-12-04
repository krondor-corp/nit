//! One file's diff, unified and coloured: in the worker's changes, with
//! a mark beside every line a thread is on; or in what changed by one
//! message of a thread.

use nit_api::threads::{ThreadInfo, ThreadState};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use super::changes::bottom;
use super::palette;
use crate::tui::app::{App, ChangesPage, DiffOf, DiffView, Page};
use crate::tui::diff::{Change, Row, RowKind};

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let height = area.height.saturating_sub(2) as usize;
    app.diff_height = height;
    let Some(page) = app.changes() else {
        return;
    };
    let threads: Vec<ThreadInfo> = match (&page.of, app.worker()) {
        (DiffOf::Worker, Some(worker)) => app.feed.threads_of(worker).cloned().collect(),
        _ => Vec::new(),
    };
    let title = title(page);
    let bottom = bottom(app, page);
    let Page::Changes(ChangesPage {
        open: Some(open), ..
    }) = &mut app.page
    else {
        return;
    };
    let view = &mut open.view;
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
        .title_bottom(bottom)
        .border_style(Style::new().fg(palette::FOCUSED));
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

/// The file open: ` src/lib.rs · 2 of 4 `.
fn title(page: &ChangesPage) -> String {
    let Some(open) = &page.open else {
        return String::new();
    };
    let changes = &page.changes;
    let order = changes.in_order();
    let at = order.iter().position(|&i| i == open.file).unwrap_or(0) + 1;
    format!(
        " {} · {at} of {} ",
        changes.files[open.file].path,
        changes.files.len()
    )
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
pub fn most_pressing(threads: &[&ThreadInfo]) -> Option<ThreadState> {
    let rank = |state: ThreadState| match state {
        ThreadState::Answered => 1,
        ThreadState::Pending | ThreadState::Delivered => 2,
        ThreadState::Resolved | ThreadState::Ignored => 3,
    };
    threads.iter().map(|t| t.state).min_by_key(|s| rank(*s))
}
