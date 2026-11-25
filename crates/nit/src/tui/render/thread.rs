//! The bottom pane: the thread under the cursor, everything said in it;
//! or, on a line with none, the worker's threads in brief.

use nit_api::threads::{Author, ThreadInfo};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};
use ratatui::Frame;

use super::palette;
use super::when::when;
use crate::tui::app::App;

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let here = app.threads_here();
    let block = Block::bordered().border_style(Style::new().fg(palette::DIM));
    let Some(thread) = app.thread() else {
        let lines = summary(app);
        let block = block.title(" threads ");
        frame.render_widget(Paragraph::new(lines).block(block), area);
        return;
    };
    let at = app.pick % here.len().max(1) + 1;
    let mut title = format!(
        " thread {at}/{} · {} · {} ",
        here.len(),
        thread.state,
        on(thread)
    );
    let shown = app.view().map(|view| view.snapshot.as_str());
    if thread.lines.is_some() && thread.snapshot.as_deref() != shown {
        title.push_str("in an earlier snapshot ");
    }
    if let Some(commit) = &thread.addressed_by {
        title.push_str(&format!(
            "· addressed by {} ",
            &commit[..commit.len().min(7)]
        ));
    }
    if thread.review.is_some() {
        title.push_str("· in a review ");
    }
    let block = block
        .title(Span::styled(title, palette::thread(thread.state)))
        .title_bottom(" r reply · x resolve · i ignore · m read · t next here ");
    let mut lines = Vec::new();
    if let Some(quote) = &thread.quote {
        for line in quote.lines() {
            lines.push(Line::styled(format!("│ {line}"), palette::DIM));
        }
        lines.push(Line::raw(""));
    }
    for message in &thread.messages {
        let who = match message.author {
            Author::You => "you",
            Author::Agent => "agent",
            Author::Nit => "nit",
        };
        lines.push(Line::from(vec![
            Span::styled(who, Style::new().add_modifier(Modifier::BOLD)),
            Span::styled(format!("  {}", when(&message.created_at)), palette::DIM),
        ]));
        for line in message.body.lines() {
            lines.push(Line::raw(format!("  {line}")));
        }
    }
    // The newest is what matters: show the end when it doesn't fit.
    let inner = area.height.saturating_sub(2) as usize;
    let scroll = lines.len().saturating_sub(inner) as u16;
    let paragraph = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false })
        .scroll((scroll, 0));
    frame.render_widget(paragraph, area);
}

/// What a thread is on, briefly.
fn on(thread: &ThreadInfo) -> String {
    match (&thread.path, thread.lines) {
        (Some(path), Some(l)) if l.start == l.end => format!("{path}:{}", l.start),
        (Some(path), Some(l)) => format!("{path}:{}-{}", l.start, l.end),
        (Some(path), None) => path.clone(),
        (None, _) => "the worker".to_string(),
    }
}

/// The worker's threads, one line each, newest first.
fn summary(app: &App) -> Vec<Line<'static>> {
    let Some(worker) = app.worker() else {
        return vec![Line::styled("no worker", palette::DIM)];
    };
    let lines: Vec<Line> = app
        .feed
        .threads_of(worker)
        .map(|thread| {
            let said = thread
                .messages
                .last()
                .and_then(|m| m.body.lines().next())
                .unwrap_or_default()
                .to_string();
            Line::from(vec![
                Span::styled(
                    format!("● {:<10}", thread.state.as_str()),
                    palette::thread(thread.state),
                ),
                Span::styled(format!("{:<24} ", on(thread)), palette::DIM),
                Span::raw(said),
            ])
        })
        .collect();
    if lines.is_empty() {
        return vec![Line::styled(
            "no threads yet: c comments on what is under the cursor, C on the worker",
            palette::DIM,
        )];
    }
    lines
}
