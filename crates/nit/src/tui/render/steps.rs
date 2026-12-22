//! A worker's steps tab: each turn under what began it, a line for each
//! thing done and said in it, what is under way last with how long it has
//! run.

use chrono::{DateTime, Utc};
use nit_api::workers::{StepInfo, StepKind};
use nit_view::{Mark, Shown};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState};
use ratatui::Frame;

use super::palette;
use super::tabs::{self, Tab};
use super::threads::{author, on};
use super::when::when;
use super::workers::for_how_long;
use crate::tui::app::{App, StepRow, StepsPage};

pub fn draw(frame: &mut Frame, area: Rect, app: &App, page: &StepsPage) {
    let now = Utc::now();
    let rows = app.step_rows();
    let mut items: Vec<ListItem> = rows
        .iter()
        .map(|row| ListItem::new(line(row, now)))
        .collect();
    if items.is_empty() {
        items.push(ListItem::new(Span::styled("  no steps yet", palette::DIM)));
    }
    let title = match app.worker() {
        Some(worker) => tabs::title(&worker.branch, Tab::Steps),
        None => Line::raw(" no worker "),
    };
    let list = List::new(items)
        .block(
            Block::bordered()
                .title(title)
                .border_style(Style::new().fg(palette::FOCUSED)),
        )
        .highlight_style(Style::new().bg(palette::SELECTED_BG));
    let selected = (!rows.is_empty()).then_some(page.at);
    let mut state = ListState::default().with_selected(selected);
    frame.render_stateful_widget(list, area, &mut state);
}

fn line(row: &StepRow<'_>, now: DateTime<Utc>) -> Line<'static> {
    match row {
        StepRow::Earlier => Line::styled("  earlier steps: enter reads them", palette::DIM),
        StepRow::Turn(prompt) => {
            let head = Style::new().add_modifier(Modifier::BOLD);
            match prompt {
                Some(prompt) => Line::from(vec![
                    Span::styled("▸ ", palette::FOCUSED),
                    Span::styled(prompt.step.subject.clone().unwrap_or_default(), head),
                    Span::styled(format!("  {}", when(&prompt.at)), palette::DIM),
                ]),
                None => Line::from(vec![
                    Span::styled("▸ ", palette::FOCUSED),
                    Span::styled("kept going", head),
                ]),
            }
        }
        StepRow::Step { step, live } => step_line(step, *live, now),
        StepRow::Message { thread, message } => {
            let about = match on(thread) {
                on if on.is_empty() => String::new(),
                on => format!(" on {on}"),
            };
            let said = message.body.lines().find(|l| !l.trim().is_empty());
            Line::from(vec![
                Span::styled("  ● ", palette::FOCUSED),
                Span::styled(author(message), Style::new().add_modifier(Modifier::BOLD)),
                Span::styled(format!("{about}: "), palette::DIM),
                Span::raw(said.unwrap_or_default().to_string()),
            ])
        }
    }
}

fn step_line(step: &StepInfo, live: bool, now: DateTime<Utc>) -> Line<'static> {
    let mark = step.mark(live);
    let colour = match mark {
        Mark::Running => palette::WAITING,
        Mark::Failed => palette::FAILED,
        Mark::Ok | Mark::Unfinished | Mark::Note => palette::DIM,
    };
    let words = match mark {
        Mark::Note if step.step.kind != StepKind::Said => Span::styled(step.words(), palette::DIM),
        _ => Span::raw(step.words()),
    };
    let mut spans = vec![Span::styled(format!("  {} ", mark.glyph()), colour), words];
    if let (Mark::Running, Ok(at)) = (mark, DateTime::parse_from_rfc3339(&step.at)) {
        let seconds = (now - at.with_timezone(&Utc)).num_seconds().max(0);
        spans.push(Span::styled(
            format!(" · {}", for_how_long(seconds)),
            colour,
        ));
    }
    Line::from(spans)
}
