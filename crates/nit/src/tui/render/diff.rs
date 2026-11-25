//! The middle pane: the opened worker's diff, unified and coloured, with
//! a mark beside every line a thread is on.

use nit_api::threads::{ThreadInfo, ThreadState};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use super::palette;
use crate::tui::app::{App, Focus, WorkerView};
use crate::tui::diff::{Change, Row, RowKind};

pub fn draw(frame: &mut Frame, area: Rect, app: &mut App) {
    let focused = app.focus == Focus::Diff;
    let border = Style::new().fg(if focused {
        palette::FOCUSED
    } else {
        palette::DIM
    });
    let Some(worker) = app.worker().cloned() else {
        let block = Block::bordered().border_style(border);
        frame.render_widget(Paragraph::new("").block(block), area);
        return;
    };
    let threads: Vec<ThreadInfo> = app.feed.threads_of(&worker).cloned().collect();
    let review = app.reviews.get(&worker.id).map(|r| r.threads.len());
    let height = area.height.saturating_sub(2) as usize;
    app.diff_height = height;
    let Some(view) = app.views.get_mut(&worker.id) else {
        let title = format!(" {}/{} ", worker.repo, worker.branch);
        let hint = "enter: open its diff, from a snapshot of its worktree as it is now";
        let block = Block::bordered().title(title).border_style(border);
        frame.render_widget(
            Paragraph::new(Span::styled(hint, palette::DIM)).block(block),
            area,
        );
        return;
    };
    if view.cursor < view.top {
        view.top = view.cursor;
    } else if view.cursor >= view.top + height {
        view.top = view.cursor + 1 - height.max(1);
    }
    let view = &*view;
    let selection = view.mark.map(|_| view.selection());
    let lines: Vec<Line> = (view.top..view.rows().len().min(view.top + height))
        .map(|at| {
            let row = &view.rows()[at];
            let mut line = row_line(view, row, &view.coloured[at], &threads);
            if focused && at == view.cursor {
                line.style = line.style.bg(palette::CURSOR_BG);
            } else if selection.as_ref().is_some_and(|s| s.contains(&at)) {
                line.style = line.style.bg(palette::SELECTED_BG);
            }
            line
        })
        .collect();
    let block = Block::bordered()
        .title(title(&worker.repo, &worker.branch, view, review))
        .border_style(border);
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn title(repo: &str, branch: &str, view: &WorkerView, review: Option<usize>) -> String {
    let short = |sha: &str| sha.chars().take(7).collect::<String>();
    let what = match view.since {
        true => format!("since {}", short(&view.from)),
        false => format!("from {}", view.from),
    };
    let mut title = format!(
        " {repo}/{branch} · {} files {what} · snapshot {} ",
        view.diff.files(),
        short(&view.snapshot)
    );
    if let Some(held) = review {
        title.push_str(&format!("· reviewing, {held} held "));
    }
    title
}

fn row_line<'a>(
    view: &WorkerView,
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
        RowKind::Worker => {
            let text = match here.len() {
                0 => "◆ on the worker: no threads (C to start one)".to_string(),
                1 => "◆ on the worker: 1 thread".to_string(),
                n => format!("◆ on the worker: {n} threads"),
            };
            Line::from(vec![
                mark,
                Span::styled(text, Style::new().add_modifier(Modifier::BOLD)),
            ])
        }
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
