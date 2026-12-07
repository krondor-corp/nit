//! The workers screen (`space w`): each of the repo's workers in brief,
//! as a card. Its branch and issue; its state; what the agent is on and
//! what waits; its PR; the last commit its branch added.

use chrono::Utc;
use nit_api::worktrees::{Activity, WorktreeInfo, WorktreeState};
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Frame;

use super::palette;
use super::threads::on;
use super::when::ago;
use crate::tui::app::{App, Doing, Tally};

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let workers = app.workers();
    let width = area.width.saturating_sub(4) as usize;
    let mut lines: Vec<Line> = Vec::new();
    let mut cursor_at = 0;
    for worker in &workers {
        let here = app.worker.as_ref() == Some(&worker.id);
        if here {
            cursor_at = lines.len();
        }
        let threads: Vec<_> = app.feed.threads_of(worker).collect();
        let tally = Tally::of(&threads, Some(worker), on);
        for mut line in card(worker, &tally, width) {
            if here {
                line.style = Style::new().bg(palette::SELECTED_BG);
            }
            lines.push(line);
        }
        lines.push(Line::raw(""));
    }
    if workers.is_empty() {
        lines.push(Line::styled("  no workers", palette::DIM));
    }
    let inner = area.height.saturating_sub(2) as usize;
    let scroll = cursor_at.saturating_sub(inner.saturating_sub(4)) as u16;
    let block = Block::bordered()
        .title(" workers ")
        .border_style(Style::new().fg(palette::FOCUSED));
    frame.render_widget(Paragraph::new(lines).block(block).scroll((scroll, 0)), area);
}

/// A worker's three lines: what is on the left, and on the right.
fn card(worker: &WorktreeInfo, tally: &Tally, width: usize) -> Vec<Line<'static>> {
    let (glyph, colour, doing) = state(worker);
    let first = (
        vec![
            Span::styled(format!(" {glyph} "), Style::new().fg(colour)),
            Span::styled(
                worker.branch.clone(),
                Style::new().add_modifier(Modifier::BOLD),
            ),
        ],
        worker.issue.clone().unwrap_or_default(),
    );
    let mut middle = vec![Span::styled(format!("   {doing}"), Style::new().fg(colour))];
    if !tally.on.is_empty() {
        middle.push(Span::styled(
            format!("  ·  on {}", tally.on.join(", ")),
            palette::doing(Doing::OnIt),
        ));
    }
    let pr = match &worker.pr {
        Some(pr) if pr.state == "open" && pr.draft => format!("PR #{} draft", pr.number),
        Some(pr) => format!("PR #{} {}", pr.number, pr.state),
        None => format!("no PR · {}", worker.pr_mode),
    };
    let mut last = Vec::new();
    for (n, label) in [
        (tally.ready, "ready"),
        (tally.given, "given"),
        (tally.queued, "queued"),
        (tally.held, "held"),
    ] {
        if n > 0 {
            let sep = if last.is_empty() { "   " } else { " · " };
            last.push(Span::styled(format!("{sep}{n} {label}"), Style::new()));
        }
    }
    if last.is_empty() {
        last.push(Span::styled("   nothing waiting", palette::DIM));
    }
    let commit = match &worker.last_commit {
        Some(commit) => format!(
            "{} {} · {}",
            &commit.id[..commit.id.len().min(7)],
            commit.subject,
            ago(&commit.at, Utc::now())
        ),
        None => "no commits yet".to_string(),
    };
    vec![
        spread(first.0, first.1, width),
        spread(middle, pr, width),
        spread(last, commit, width),
    ]
}

/// The state's glyph, colour and words: `● working`, `◌ exited`.
pub(super) fn state(worker: &WorktreeInfo) -> (&'static str, Color, String) {
    let colour = palette::worker(worker.state);
    match (worker.state, worker.activity) {
        (WorktreeState::Running, Some(Activity::Working)) => ("●", colour, "working".into()),
        (WorktreeState::Running, Some(Activity::Waiting)) => {
            ("●", palette::FAILED, "waiting on you".into())
        }
        (WorktreeState::Running, _) => ("○", colour, "idle".into()),
        (WorktreeState::Exited, _) => ("◌", colour, "exited".into()),
        (state, _) => ("◌", colour, state.to_string()),
    }
}

/// `left`, then `right` against the far edge.
fn spread(left: Vec<Span<'static>>, right: String, width: usize) -> Line<'static> {
    let used: usize = left.iter().map(|s| s.content.chars().count()).sum();
    let room = width.saturating_sub(used + right.chars().count() + 1);
    let mut spans = left;
    spans.push(Span::raw(" ".repeat(room.max(1))));
    spans.push(Span::styled(right, palette::DIM));
    Line::from(spans)
}
