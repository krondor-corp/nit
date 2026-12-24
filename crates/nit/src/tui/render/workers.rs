//! The workers screen (`space w`): each of the repo's workers in brief,
//! as a card. Its branch and issue; its state; what the agent is on and
//! what waits; its PR; the last commit its branch added. One in a
//! profile's home has no branch: its name, and whose home it is in.

use chrono::{DateTime, Utc};
use nit_api::workers::{StepInfo, StepKind, StepStatus};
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
    let in_home = worker.home_of.is_some();
    let pr = match &worker.pr {
        _ if in_home => "in its profile's home".to_string(),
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
        None if in_home => String::new(),
        None => "no commits yet".to_string(),
    };
    vec![
        spread(first.0, first.1, width),
        spread(middle, pr, width),
        spread(last, commit, width),
    ]
}

/// The state's glyph, colour and words: `● working`, `◌ exited`; for a
/// working agent, its latest step: `● Bash make check · 40s`.
pub(super) fn state(worker: &WorktreeInfo) -> (&'static str, Color, String) {
    let colour = palette::worker(worker.state);
    match (worker.state, worker.activity) {
        (WorktreeState::Running, Some(Activity::Working)) => {
            let doing = worker
                .step
                .as_ref()
                .and_then(|step| step_words(step, Utc::now()));
            ("●", colour, doing.unwrap_or_else(|| "working".into()))
        }
        (WorktreeState::Running, Some(Activity::Waiting)) => {
            ("●", palette::FAILED, "waiting on you".into())
        }
        (WorktreeState::Running, _) => ("○", colour, "idle".into()),
        (WorktreeState::Exited, _) => ("◌", colour, "exited".into()),
        (state, _) => ("◌", colour, state.to_string()),
    }
}

/// What a working agent's latest step says it is doing: the tool and
/// what it is on, and how long a call has run; the first line of what
/// it said; `thinking` after a prompt. `None` for a step that says nothing of a turn.
///
/// The web app says the same (`crates/nit-web/src/status.rs`).
fn step_words(step: &StepInfo, now: DateTime<Utc>) -> Option<String> {
    let reported = &step.step;
    match reported.kind {
        StepKind::Tool => {
            let mut words = reported.tool.clone().unwrap_or_else(|| "a tool".into());
            if let Some(subject) = &reported.subject {
                words = format!("{words} {subject}");
            }
            match reported.status {
                Some(StepStatus::Running) => {
                    let at = DateTime::parse_from_rfc3339(&step.at).ok()?;
                    let seconds = (now - at.with_timezone(&Utc)).num_seconds().max(0);
                    Some(format!("{words} · {}", for_how_long(seconds)))
                }
                Some(StepStatus::Failed) => Some(format!("{words} · failed")),
                _ => Some(words),
            }
        }
        StepKind::Said => reported.subject.clone(),
        StepKind::Prompt => Some("thinking".into()),
        StepKind::Compacted => Some("compacting".into()),
        StepKind::Stopped | StepKind::Waiting => None,
    }
}

/// `40s`, `3m`, `2h`.
pub(super) fn for_how_long(seconds: i64) -> String {
    match seconds {
        ..60 => format!("{seconds}s"),
        60..3600 => format!("{}m", seconds / 60),
        _ => format!("{}h", seconds / 3600),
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn step(fields: serde_json::Value) -> StepInfo {
        let mut step = json!({ "seq": 1, "at": "2026-12-14T12:00:00Z" });
        step.as_object_mut()
            .unwrap()
            .extend(fields.as_object().unwrap().clone());
        serde_json::from_value(step).unwrap()
    }

    #[test]
    fn a_working_agent_is_shown_by_its_latest_step() {
        let now: DateTime<Utc> = "2026-12-14T12:00:40Z".parse().unwrap();
        let running = step(json!({
            "kind": "tool", "tool": "Bash", "subject": "make check", "status": "running",
        }));
        assert_eq!(
            step_words(&running, now).as_deref(),
            Some("Bash make check · 40s")
        );
        let failed = step(json!({ "kind": "tool", "tool": "Bash", "status": "failed" }));
        assert_eq!(step_words(&failed, now).as_deref(), Some("Bash · failed"));
        let ok = step(json!({
            "kind": "tool", "tool": "Edit", "subject": "src/a.rs", "status": "ok",
        }));
        assert_eq!(step_words(&ok, now).as_deref(), Some("Edit src/a.rs"));
        let prompt = step(json!({ "kind": "prompt", "text": "go" }));
        assert_eq!(step_words(&prompt, now).as_deref(), Some("thinking"));
        assert_eq!(step_words(&step(json!({ "kind": "stopped" })), now), None);
    }
}
