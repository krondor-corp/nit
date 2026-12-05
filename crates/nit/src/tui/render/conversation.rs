//! A thread as a conversation: what it is on, then each message, and
//! under each what changed in the worktree by the time it was said; last,
//! what changed since, up to now. The cursor is on one message (or now),
//! and what changed by it is shown underneath: `enter` opens it.

use nit_api::threads::{MessageInfo, ThreadInfo, ThreadState};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};
use ratatui::Frame;

use super::diff::preview;
use super::palette;
use super::threads::{author, on, whose};
use super::when::when;
use crate::tui::app::{Conversation, Doing, Step};
use crate::tui::diff::Diff;

pub fn draw(
    frame: &mut Frame,
    area: Rect,
    conversation: &Conversation,
    thread: &ThreadInfo,
    doing: Doing,
) {
    let mut lines: Vec<Line> = Vec::new();
    // Where the cursor's message starts, to keep it on screen.
    let mut cursor_at = 0;
    if let Some(quote) = &thread.quote {
        for line in quote.lines() {
            lines.push(Line::styled(format!("  │ {line}"), palette::DIM));
        }
        lines.push(Line::raw(""));
    }
    for (at, message) in thread.messages.iter().enumerate() {
        let here = at == conversation.at;
        if here {
            cursor_at = lines.len();
        }
        message_lines(&mut lines, message, here);
        let step = conversation.steps.get(at).and_then(Option::as_ref);
        match (at, step) {
            // A task's first message is where the work starts from.
            (0, None) if thread.task => {
                lines.push(Line::styled("    ◇ the start", palette::DIM));
            }
            _ => lines.push(change_line(step, "changed by then", here)),
        }
        lines.push(Line::raw(""));
    }
    let here = conversation.on_now();
    if here {
        cursor_at = lines.len();
    }
    lines.push(change_line(
        conversation.now.as_ref(),
        "since, up to now",
        here,
    ));

    let title = match on(thread) {
        on if on.is_empty() => format!(" {doing} "),
        on => format!(" {on} · {doing} "),
    };
    let title = Span::styled(title, palette::doing(doing));
    let block = Block::bordered()
        .title(title)
        .title_bottom(match thread.state {
            // Closed: replying is what reopens it.
            ThreadState::Resolved | ThreadState::Ignored => {
                " enter its changes · c reply · esc back "
            }
            _ => " enter its changes · c reply · x resolve · i ignore · esc back ",
        })
        .border_style(Style::new().fg(palette::FOCUSED));
    // What changed by the message the cursor is on, underneath, when
    // there is room for it.
    let (area, below) = match area.height >= MIN_SPLIT {
        true => {
            let [top, bottom] =
                Layout::vertical([Constraint::Percentage(55), Constraint::Fill(1)]).areas(area);
            (top, Some(bottom))
        }
        false => (area, None),
    };
    let inner = area.height.saturating_sub(2) as usize;
    let scroll = cursor_at.saturating_sub(inner / 2) as u16;
    let paragraph = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false })
        .scroll((scroll, 0));
    frame.render_widget(paragraph, area);
    if let Some(below) = below {
        draw_step(frame, below, conversation, thread);
    }
}

/// How tall the pane must be for a message's changes to fit under it.
const MIN_SPLIT: u16 = 16;

/// What changed by the message the cursor is on (or since the last).
fn draw_step(frame: &mut Frame, area: Rect, conversation: &Conversation, thread: &ThreadInfo) {
    let whose = match thread.messages.get(conversation.at) {
        Some(message) => format!("what changed by {}", whose(message)),
        None => "since the last message, up to now".to_string(),
    };
    let (title, lines) = match conversation.step() {
        Some(step) => (
            format!(" {whose} · {} ", step.summary),
            preview(&Diff::parse(&step.diff)),
        ),
        None => (
            format!(" {whose} "),
            vec![Line::styled(
                "  no snapshot to show changes from",
                palette::DIM,
            )],
        ),
    };
    let block = Block::bordered()
        .title(title)
        .border_style(Style::new().fg(palette::DIM));
    frame.render_widget(Paragraph::new(lines).block(block), area);
}

fn message_lines(lines: &mut Vec<Line<'_>>, message: &MessageInfo, here: bool) {
    let who = author(message);
    let marker = if here { "▸ " } else { "  " };
    let head = Style::new().add_modifier(Modifier::BOLD);
    let mut header = vec![
        Span::styled(marker, palette::FOCUSED),
        Span::styled(who, head),
        Span::styled(format!("  {}", when(&message.created_at)), palette::DIM),
    ];
    if let (Some(path), Some(l)) = (&message.path, message.lines) {
        let on = match l.start == l.end {
            true => format!("{path}:{}", l.start),
            false => format!("{path}:{}-{}", l.start, l.end),
        };
        header.push(Span::styled(format!("  on {on}"), palette::DIM));
    }
    let mut header = Line::from(header);
    if here {
        header.style = Style::new().bg(palette::SELECTED_BG);
    }
    lines.push(header);
    if let Some(quote) = &message.quote {
        for line in quote.lines() {
            lines.push(Line::styled(format!("    │ {line}"), palette::DIM));
        }
    }
    for line in message.body.lines() {
        lines.push(Line::raw(format!("    {line}")));
    }
}

fn change_line(step: Option<&Step>, what: &str, here: bool) -> Line<'static> {
    let said = match step {
        Some(step) => format!("    ◇ {what}: {}", step.summary),
        None => format!("    ◇ {what}: unknown (no snapshot)"),
    };
    let style = match (step.is_some_and(|s| s.summary != "no changes"), here) {
        (true, true) => Style::new()
            .fg(palette::FOCUSED)
            .add_modifier(Modifier::BOLD),
        (true, false) => Style::new().fg(palette::FOCUSED),
        (false, _) => Style::new().fg(palette::DIM),
    };
    Line::styled(said, style)
}
