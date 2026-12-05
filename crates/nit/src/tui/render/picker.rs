//! The repo picker, over the screen: what was typed, then the repos
//! that match, each with what it has going on.

use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, List, ListItem, ListState};
use ratatui::Frame;

use super::palette;
use crate::tui::app::{App, Picker};

pub fn draw(frame: &mut Frame, area: Rect, app: &App, picker: &Picker) {
    let matches = picker.matches(&app.feed.repos);
    let width = 60.min(area.width);
    // At least its frame and one line, and never more than there is.
    let height = (matches.len() as u16 + 4).max(5).min(area.height);
    let at = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 3,
        width,
        height,
    };
    let mut items = vec![
        ListItem::new(Line::from(vec![
            Span::styled("> ", palette::FOCUSED),
            Span::raw(picker.query.as_str()),
            Span::styled("▏", palette::FOCUSED),
        ])),
        ListItem::new(""),
    ];
    for repo in &matches {
        let on = app.repo.as_deref() == Some(repo.name.as_str());
        let workers = app
            .feed
            .workers
            .iter()
            .filter(|w| w.repo == repo.name)
            .count();
        let waiting = app
            .feed
            .inbox
            .threads
            .iter()
            .filter(|t| t.repo == repo.name)
            .count()
            + app
                .feed
                .inbox
                .stopped
                .iter()
                .filter(|w| w.repo == repo.name)
                .count();
        let mut spans = vec![
            Span::raw(format!("{}{:<24}", if on { "• " } else { "  " }, repo.name)),
            Span::styled(format!("{workers} workers"), palette::DIM),
        ];
        if waiting > 0 {
            spans.push(Span::styled(
                format!(" · ● {waiting} waiting"),
                palette::WAITING,
            ));
        }
        items.push(ListItem::new(Line::from(spans)));
    }
    if matches.is_empty() {
        items.push(ListItem::new(Span::styled(
            "  no repo matches",
            palette::DIM,
        )));
    }
    let list = List::new(items)
        .block(
            Block::bordered()
                .title(" repo ")
                .border_style(Style::new().fg(palette::FOCUSED)),
        )
        .highlight_style(
            Style::new()
                .bg(palette::SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        );
    let selected = (!matches.is_empty()).then(|| picker.at.min(matches.len() - 1) + 2);
    let mut state = ListState::default().with_selected(selected);
    frame.render_widget(Clear, at);
    frame.render_stateful_widget(list, at, &mut state);
}
