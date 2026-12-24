//! A worker's tabs, as a pane's title: ` try/gh │ threads  steps  changes  reviews `,
//! the one shown bright. A worker in a home has the first two only: it has
//! no diff, and so no reviews of one.

use nit_api::worktrees::WorktreeInfo;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use super::palette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Threads,
    Steps,
    Changes,
    Reviews,
}

pub fn title(worker: Option<&WorktreeInfo>, on: Tab) -> Line<'static> {
    let tab = |name: &'static str, this: Tab| match this == on {
        true => Span::styled(
            format!(" {name} "),
            Style::new()
                .fg(palette::FOCUSED)
                .add_modifier(Modifier::BOLD),
        ),
        false => Span::styled(format!(" {name} "), palette::DIM),
    };
    let branch = worker.map_or("", |w| w.branch.as_str());
    let mut tabs = vec![
        Span::raw(format!(" {branch} ")),
        Span::styled("│", palette::DIM),
        tab("threads", Tab::Threads),
        tab("steps", Tab::Steps),
    ];
    if worker.is_none_or(|w| w.home_of.is_none()) {
        tabs.push(tab("changes", Tab::Changes));
        tabs.push(tab("reviews", Tab::Reviews));
    }
    Line::from(tabs)
}
