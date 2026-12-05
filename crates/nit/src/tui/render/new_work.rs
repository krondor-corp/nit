//! The new-work screen: a task to write, a new issue to file (for one of
//! the repo's pickup rules, or none), then the repo's open issues, with ◆
//! on each that pickup would start by itself.

use nit_api::pickup::{PickupDecision, PickupIssue};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState};
use ratatui::Frame;

use super::palette;
use crate::tui::app::{NewWork, Pick};

/// What marks an issue pickup would start by itself.
pub const AUTO: &str = "◆";

pub fn draw(frame: &mut Frame, area: Rect, work: &NewWork) {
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
        items.push(ListItem::new(line(pick, work)));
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

/// How many lines start something new (a task, an issue) before the
/// repo's issues.
const NEW: usize = 2;

fn line<'a>(pick: &Pick<'a>, work: &'a NewWork) -> Line<'a> {
    match pick {
        Pick::Task => Line::from(vec![
            Span::styled("  + ", palette::FOCUSED),
            Span::styled("task", Style::new().add_modifier(Modifier::BOLD)),
        ]),
        Pick::NewIssue => {
            let rule = work.rule.and_then(|n| work.board.rules.get(n - 1));
            let (for_whom, colour) = match rule {
                Some(rule) => (
                    format!("{AUTO} rule {} → {}", rule.rule, rule.agent),
                    palette::WAITING,
                ),
                None => ("no rule".to_string(), palette::DIM),
            };
            Line::from(vec![
                Span::styled("  + ", palette::FOCUSED),
                Span::styled("issue", Style::new().add_modifier(Modifier::BOLD)),
                Span::raw("  "),
                Span::styled(for_whom, colour),
            ])
        }
        Pick::Issue(issue) => issue_line(issue),
    }
}

fn issue_line(issue: &PickupIssue) -> Line<'_> {
    let auto = matches!(issue.decision, PickupDecision::Take { .. });
    let mut spans = vec![
        Span::styled(
            if auto {
                format!("{AUTO} ")
            } else {
                "  ".to_string()
            },
            palette::WAITING,
        ),
        Span::styled(format!("{:<9}", issue.identifier), palette::DIM),
        Span::raw(format!("{:<44} ", clip(&issue.title, 44))),
        Span::styled(format!("{:<12}", issue.state), palette::DIM),
    ];
    let said = match &issue.decision {
        PickupDecision::Take { rule, agent } => {
            Some((format!("rule {rule} → {agent}"), palette::WAITING))
        }
        PickupDecision::Blocked { blocked_by } => Some((
            format!("blocked by {}", blocked_by.join(", ")),
            palette::FAILED,
        )),
        PickupDecision::Tracked { branch } => Some((format!("worked in {branch}"), palette::DIM)),
        PickupDecision::NoRule | PickupDecision::NotUnstarted => None,
    };
    if let Some((said, colour)) = said {
        spans.push(Span::styled(said, colour));
    }
    Line::from(spans)
}

/// `text`, cut to `width` characters.
fn clip(text: &str, width: usize) -> String {
    match text.chars().count() > width {
        true => format!("{}…", text.chars().take(width - 1).collect::<String>()),
        false => text.to_string(),
    }
}
