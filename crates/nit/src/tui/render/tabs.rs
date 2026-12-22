//! A worker's tabs, as a pane's title: ` try/gh │ threads  steps  changes  reviews `,
//! the one shown bright.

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

pub fn title(branch: &str, on: Tab) -> Line<'static> {
    let tab = |name: &'static str, this: Tab| match this == on {
        true => Span::styled(
            format!(" {name} "),
            Style::new()
                .fg(palette::FOCUSED)
                .add_modifier(Modifier::BOLD),
        ),
        false => Span::styled(format!(" {name} "), palette::DIM),
    };
    Line::from(vec![
        Span::raw(format!(" {branch} ")),
        Span::styled("│", palette::DIM),
        tab("threads", Tab::Threads),
        tab("steps", Tab::Steps),
        tab("changes", Tab::Changes),
        tab("reviews", Tab::Reviews),
    ])
}
