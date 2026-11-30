//! The new-work screen: a task to write, then the repo's open issues,
//! with ◆ on each that pickup would start by itself.

use nit_api::pickup::PickupIssue;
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
    let agent = match &work.agent {
        Some(agent) => agent.clone(),
        None => "the repo's, or the rule's".to_string(),
    };
    let title = format!(" new work · {} · agent: {agent} (a) ", work.repo);
    let mut items: Vec<ListItem> = work
        .picks()
        .iter()
        .map(|pick| ListItem::new(line(pick)))
        .collect();
    if let Some(error) = &work.board.error {
        items.push(ListItem::new(""));
        items.push(ListItem::new(Span::styled(
            format!("  no issues: {error}"),
            palette::FAILED,
        )));
    } else if work.board.issues.is_empty() {
        items.push(ListItem::new(Span::styled(
            "  no open issues in Linear",
            palette::DIM,
        )));
    }
    let list = List::new(items)
        .block(
            Block::bordered()
                .title(title)
                .title_bottom(format!(" {AUTO} pickup would start it by itself "))
                .border_style(Style::new().fg(palette::FOCUSED)),
        )
        .highlight_style(
            Style::new()
                .bg(palette::SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        );
    let mut state = ListState::default().with_selected(Some(work.at));
    frame.render_stateful_widget(list, area, &mut state);
}

fn line<'a>(pick: &Pick<'a>) -> Line<'a> {
    match pick {
        Pick::Task => Line::from(vec![
            Span::styled("  + ", palette::FOCUSED),
            Span::raw("a task…"),
            Span::styled("  a branch, then what to do, in your editor", palette::DIM),
        ]),
        Pick::Issue(issue) => issue_line(issue),
    }
}

fn issue_line(issue: &PickupIssue) -> Line<'_> {
    let auto = issue.decision == "take";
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
    let said = match issue.decision.as_str() {
        "take" => Some((
            format!(
                "rule {} → {}",
                issue.rule.unwrap_or(0),
                issue.agent.as_deref().unwrap_or("?")
            ),
            palette::WAITING,
        )),
        "blocked" => Some((
            format!("blocked by {}", issue.blocked_by.join(", ")),
            palette::FAILED,
        )),
        "tracked" => Some((
            format!("worked in {}", issue.branch.as_deref().unwrap_or("?")),
            palette::DIM,
        )),
        _ => None,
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
