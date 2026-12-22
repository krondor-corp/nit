//! The new-work screen: a task to write, a new issue to file (for one of
//! the repo's pickup rules, or none), a worktree made outside nit to
//! attach (then the session in it), then the repo's open issues, with ◆
//! on each that pickup would start by itself. An issue in progress has
//! its state lit; one a worker is on says what that worker is doing.

use nit_api::linear::IssueState;
use nit_api::pickup::{PickupDecision, PickupIssue};
use nit_api::worktrees::{Stray, StraySession, WorktreeInfo};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState};
use ratatui::Frame;

use super::palette;
use super::when::when;
use super::workers;
use crate::tui::app::{App, Doing, NewWork, Pick, Wizard, NEW};

/// What marks an issue pickup would start by itself.
pub const AUTO: &str = "◆";

pub fn draw(frame: &mut Frame, area: Rect, work: &NewWork, app: &App) {
    if let Some(wizard) = &work.wizard {
        return draw_wizard(frame, area, work, wizard);
    }
    let agent = work.agent.as_deref().unwrap_or("default");
    let pr = if work.draft { "draft" } else { "ready" };
    let picks = work.picks();
    let mut items: Vec<ListItem> = Vec::new();
    for (at, pick) in picks.iter().enumerate() {
        // What you start new, then what is there already.
        if at == NEW {
            let rule = "─".repeat(area.width.saturating_sub(4) as usize);
            items.push(ListItem::new(Span::styled(
                format!(" {rule}"),
                palette::DIM,
            )));
        }
        items.push(ListItem::new(line(pick, app)));
    }
    if let Some(error) = &work.board.error {
        items.push(ListItem::new(Span::styled(
            format!("  {error}"),
            palette::FAILED,
        )));
    } else if work.board.issues.is_empty() {
        items.push(ListItem::new(Span::styled(
            "  no open issues",
            palette::DIM,
        )));
    }
    let list = List::new(items)
        .block(
            Block::bordered()
                .title(format!(" new work · {} ", work.repo))
                .title_bottom(format!(" agent {agent} · PR {pr} "))
                .border_style(Style::new().fg(palette::FOCUSED)),
        )
        .highlight_style(
            Style::new()
                .bg(palette::SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        );
    // The rule between the new and the issues is not a line to be on.
    let row = if work.at >= NEW { work.at + 1 } else { work.at };
    let mut state = ListState::default().with_selected(Some(row));
    frame.render_stateful_widget(list, area, &mut state);
}

/// A task's agent; a new issue's status, then its rule; an attach's
/// worktree, then its session.
fn draw_wizard(frame: &mut Frame, area: Rect, work: &NewWork, wizard: &Wizard) {
    let issue = |step: &str| format!(" new issue · {} · {step} ", work.repo);
    let (title, items, at): (String, Vec<ListItem>, usize) = match wizard {
        Wizard::Agent { branch, at } => {
            let items = work
                .agents
                .iter()
                .map(|agent| {
                    let mut about: Vec<&str> = work.model(agent).into_iter().collect();
                    if work.default_agent.as_ref() == Some(agent) {
                        about.push("default");
                    }
                    ListItem::new(Line::from(vec![
                        Span::raw(format!("  {agent:<16}")),
                        Span::styled(about.join(" · "), palette::DIM),
                    ]))
                })
                .collect();
            let title = format!(" new task · {}/{branch} · agent ", work.repo);
            (title, items, *at)
        }
        Wizard::State { at } => {
            let items = work
                .board
                .states
                .iter()
                .map(|state| ListItem::new(format!("  {state}")))
                .collect();
            (issue("state"), items, *at)
        }
        Wizard::Rule { at, .. } => {
            let mut items: Vec<ListItem> = work
                .board
                .rules
                .iter()
                .map(|rule| {
                    ListItem::new(Line::from(vec![
                        Span::styled(
                            format!("{AUTO} rule {} → {:<10}", rule.rule, rule.agent),
                            palette::WAITING,
                        ),
                        Span::styled(rule.says.clone(), palette::DIM),
                    ]))
                })
                .collect();
            items.push(ListItem::new("  no rule"));
            (issue("rule"), items, *at)
        }
        Wizard::Worktree { at } => {
            let items = work.strays.iter().map(stray_line).collect();
            (format!(" attach · {} · worktree ", work.repo), items, *at)
        }
        Wizard::Session { stray, at } => {
            let Some(stray) = work.strays.get(*stray) else {
                return;
            };
            let mut items: Vec<ListItem> = stray.sessions.iter().map(session_line).collect();
            items.push(ListItem::new(Line::from(vec![
                Span::styled("  + ", palette::FOCUSED),
                Span::styled("new session", Style::new().add_modifier(Modifier::BOLD)),
            ])));
            let title = format!(" attach · {}/{} · session ", work.repo, stray.branch);
            (title, items, *at)
        }
    };
    let list = List::new(items)
        .block(
            Block::bordered()
                .title(title)
                .border_style(Style::new().fg(palette::FOCUSED)),
        )
        .highlight_style(
            Style::new()
                .bg(palette::SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        );
    let mut state = ListState::default().with_selected(Some(at));
    frame.render_stateful_widget(list, area, &mut state);
}

fn line<'a>(pick: &Pick<'a>, app: &App) -> Line<'a> {
    match pick {
        Pick::Task => Line::from(vec![
            Span::styled("  + ", palette::FOCUSED),
            Span::styled("task", Style::new().add_modifier(Modifier::BOLD)),
        ]),
        Pick::NewIssue => Line::from(vec![
            Span::styled("  + ", palette::FOCUSED),
            Span::styled("issue", Style::new().add_modifier(Modifier::BOLD)),
        ]),
        Pick::Attach => Line::from(vec![
            Span::styled("  + ", palette::FOCUSED),
            Span::styled("attach", Style::new().add_modifier(Modifier::BOLD)),
            Span::styled("  a worktree made outside nit", palette::DIM),
        ]),
        Pick::Issue(issue) => issue_line(issue, app.worker_on(&issue.identifier)),
    }
}

/// An issue: ◆ if pickup would start it, or its worker's state if one
/// is on it; its state, lit while in progress; then what pickup says, or
/// what its worker is doing.
fn issue_line<'a>(issue: &'a PickupIssue, worker: Option<&WorktreeInfo>) -> Line<'a> {
    let worked = worker.map(|worker| (worker, workers::state(worker)));
    let mark = match (&worked, &issue.decision) {
        (Some((_, (glyph, colour, _))), _) => Span::styled(format!("{glyph} "), *colour),
        (None, PickupDecision::Take { .. }) => Span::styled(format!("{AUTO} "), palette::WAITING),
        (None, _) => Span::raw("  "),
    };
    let state = match issue.state {
        IssueState::Started => Style::new().fg(palette::doing(Doing::OnIt)),
        _ => Style::new().fg(palette::DIM),
    };
    let mut spans = vec![
        mark,
        Span::styled(format!("{:<9}", issue.identifier), palette::DIM),
        Span::raw(format!("{:<44} ", clip(&issue.title, 44))),
        Span::styled(format!("{:<12}", issue.state.as_str()), state),
    ];
    let said = match (&worked, &issue.decision) {
        (Some((worker, (_, colour, doing))), _) => {
            Some((format!("{doing} in {}", worker.branch), *colour))
        }
        (None, PickupDecision::Take { rule, agent }) => {
            Some((format!("rule {rule} → {agent}"), palette::WAITING))
        }
        (None, PickupDecision::Blocked { blocked_by }) => Some((
            format!("blocked by {}", blocked_by.join(", ")),
            palette::FAILED,
        )),
        (None, PickupDecision::Tracked { branch }) => {
            Some((format!("worked in {branch}"), palette::DIM))
        }
        (None, PickupDecision::NoRule | PickupDecision::NotUnstarted) => None,
    };
    if let Some((said, colour)) = said {
        spans.push(Span::styled(said, colour));
    }
    Line::from(spans)
}

/// A worktree nit does not track: its branch, how many sessions were
/// had there and when the last was, and what of its harness still runs
/// there; then where it is.
fn stray_line(stray: &Stray) -> ListItem<'_> {
    let sessions = match stray.sessions.as_slice() {
        [] => "no session".to_string(),
        [one] => format!("1 session · {}", when(&one.written_at)),
        [newest, ..] => format!(
            "{} sessions · {}",
            stray.sessions.len(),
            when(&newest.written_at)
        ),
    };
    let mut spans = vec![
        Span::raw(format!("  {:<32} ", clip(&stray.branch, 32))),
        Span::styled(format!("{sessions:<26} "), palette::DIM),
    ];
    if let Some(running) = &stray.running {
        spans.push(Span::styled(format!("{running} running "), palette::FAILED));
    }
    spans.push(Span::styled(stray.path.as_str(), palette::DIM));
    ListItem::new(Line::from(spans))
}

/// A session had in a stray: when it was last written, what was first
/// said in it, and whether resuming it copies it from your own config.
fn session_line(session: &StraySession) -> ListItem<'_> {
    let said = session.first_prompt.as_deref().unwrap_or("(nothing said)");
    let mut spans = vec![
        Span::styled(format!("  {}  ", when(&session.written_at)), palette::DIM),
        Span::raw(format!("{:<56} ", clip(said, 56))),
    ];
    if session.copied {
        spans.push(Span::styled("from your own config", palette::DIM));
    }
    ListItem::new(Line::from(spans))
}

/// `text`, cut to `width` characters.
fn clip(text: &str, width: usize) -> String {
    match text.chars().count() > width {
        true => format!("{}…", text.chars().take(width - 1).collect::<String>()),
        false => text.to_string(),
    }
}
