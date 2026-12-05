//! One file's diff, unified and coloured: in the worker's changes, with
//! a mark beside every line a thread is on; or in what changed by one
//! message of a thread.

use nit_api::threads::{ThreadInfo, ThreadState};
use nit_api::worktrees::WorktreeInfo;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use super::changes::bottom;
use super::palette;
use super::threads::author;
use crate::tui::app::{App, ChangesPage, DiffView, Doing, Inline, Item, Page, Placed};
use crate::tui::diff::{Change, Diff, RowKind};

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let height = area.height.saturating_sub(2) as usize;
    app.diff_height = height;
    let Some(page) = app.changes() else {
        return;
    };
    let title = title(page);
    let bottom = bottom(app, page);
    let worker = app.worker().cloned();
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
    let mut lines: Vec<Line> = (view.top..view.items().len().min(view.top + height))
        .map(|at| {
            let mut line = match view.items()[at] {
                Item::Row(row) => row_line(view, row),
                Item::Head(thread) => head_line(&view.threads()[thread], worker.as_ref()),
                Item::Said {
                    thread,
                    message,
                    line,
                } => said_line(&view.threads()[thread], message, line),
            };
            if at == view.cursor {
                line.style = line.style.bg(palette::CURSOR_BG);
            } else if view.selected(at) {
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

/// How far in a thread under code starts: past the mark, the line
/// numbers and the sign.
const THREAD_INDENT: &str = "              ";

/// A thread's heading: `▾ ● answered · lines 2-3 · 2 messages`; folded,
/// what was said last instead of how many.
fn head_line(inline: &Inline, worker: Option<&WorktreeInfo>) -> Line<'static> {
    let thread = &inline.thread;
    let doing = Doing::of(thread, worker);
    let fold = if inline.open { "▾" } else { "▸" };
    let on = match (inline.placed, thread.lines) {
        (Placed::Lines { start, end }, _) if start == end => format!("line {start}"),
        (Placed::Lines { start, end }, _) => format!("lines {start}-{end}"),
        (Placed::Outdated, Some(was)) if was.start == was.end => {
            format!("outdated: was line {}", was.start)
        }
        (Placed::Outdated, Some(was)) => format!("outdated: was lines {}-{}", was.start, was.end),
        _ => "the file".to_string(),
    };
    let rest = match (inline.open, thread.messages.last()) {
        (false, Some(last)) => format!(
            "{}: {}",
            author(last),
            last.body.lines().next().unwrap_or_default()
        ),
        _ => match thread.messages.len() {
            1 => "1 message".to_string(),
            n => format!("{n} messages"),
        },
    };
    Line::from(vec![
        Span::raw(THREAD_INDENT),
        Span::styled(format!("{fold} ● {doing}"), palette::doing(doing)),
        Span::styled(format!(" · {on} · "), palette::DIM),
        Span::raw(rest),
    ])
}

/// Line `line` of message `message`: its author on the first.
fn said_line(inline: &Inline, message: usize, line: usize) -> Line<'static> {
    let said = &inline.thread.messages[message];
    let who = author(said);
    let text = said.body.lines().nth(line).unwrap_or_default().to_string();
    let lead = match line {
        0 => Span::styled(format!("{who}: "), palette::DIM),
        _ => Span::raw(" ".repeat(who.chars().count() + 2)),
    };
    Line::from(vec![
        Span::raw(THREAD_INDENT),
        Span::styled("│ ", palette::DIM),
        lead,
        Span::raw(text),
    ])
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

fn row_line(view: &DiffView, at: usize) -> Line<'static> {
    let row = &view.rows()[at];
    let code = &view.coloured[at];
    let here: Vec<&ThreadInfo> = view.on_row(at).collect();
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

/// A diff drawn plainly, without syntax colours or marks: a preview.
pub fn preview(diff: &Diff) -> Vec<Line<'static>> {
    if diff.rows().is_empty() {
        return vec![Line::styled("  no changes", palette::DIM)];
    }
    diff.rows()
        .iter()
        .map(|row| match &row.kind {
            RowKind::File { added, removed } => Line::from(vec![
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
            RowKind::Hunk(header) => Line::styled(header.clone(), Style::new().fg(palette::HUNK)),
            RowKind::Line(change) => {
                let (sign, bg) = match change {
                    Change::Added => ("+", Some(palette::ADDED_BG)),
                    Change::Removed => ("-", Some(palette::REMOVED_BG)),
                    Change::Context => (" ", None),
                };
                let number = row
                    .new
                    .or(row.old)
                    .map_or("    ".to_string(), |n| format!("{n:>4}"));
                let line = Line::from(vec![
                    Span::styled(format!("{number} "), palette::DIM),
                    Span::raw(format!("{sign} {}", row.text)),
                ]);
                match bg {
                    Some(bg) => line.style(Style::new().bg(bg)),
                    None => line,
                }
            }
        })
        .collect()
}
