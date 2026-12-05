//! A thread as a conversation: what it is on, then each message, with
//! how much changed in the worktree since the one before (`2 files +3
//! -1`); last, now, with how much changed since. The cursor is on one
//! message (or now): `enter` opens its changes.

use nit_api::threads::{MessageInfo, ThreadInfo, ThreadState};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph, Wrap};
use ratatui::Frame;

use super::palette;
use super::threads::{author, on};
use super::when::when;
use crate::tui::app::{Conversation, Doing, Step};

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
        let step = conversation.steps.get(at).and_then(Option::as_ref);
        message_lines(&mut lines, message, step, here);
        lines.push(Line::raw(""));
    }
    let here = conversation.on_now();
    if here {
        cursor_at = lines.len();
    }
    lines.push(now_line(conversation.now.as_ref(), here));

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
    let inner = area.height.saturating_sub(2) as usize;
    let scroll = cursor_at.saturating_sub(inner / 2) as u16;
    let paragraph = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false })
        .scroll((scroll, 0));
    frame.render_widget(paragraph, area);
}

/// A message: who said it, when, and how much changed since the one
/// before; what it quotes, then what it says.
fn message_lines(
    lines: &mut Vec<Line<'_>>,
    message: &MessageInfo,
    step: Option<&Step>,
    here: bool,
) {
    let who = author(message);
    let marker = if here { "▸ " } else { "  " };
    let head = Style::new().add_modifier(Modifier::BOLD);
    let mut header = vec![
        Span::styled(marker, palette::FOCUSED),
        Span::styled(who, head),
        Span::styled(format!("  {}", when(&message.created_at)), palette::DIM),
    ];
    header.extend(changed(step));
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

/// How much changed in `step`, if anything did: `  · 2 files +3 -1`.
fn changed(step: Option<&Step>) -> Option<Span<'static>> {
    let step = step.filter(|step| step.summary != "no changes")?;
    Some(Span::styled(
        format!("  · {}", step.summary),
        palette::FOCUSED,
    ))
}

/// The last place: now, and how much changed since the last message.
fn now_line(step: Option<&Step>, here: bool) -> Line<'static> {
    let marker = if here { "▸ " } else { "  " };
    let mut spans = vec![
        Span::styled(marker, palette::FOCUSED),
        Span::styled("now", Style::new().add_modifier(Modifier::BOLD)),
    ];
    spans.extend(changed(step));
    let mut line = Line::from(spans);
    if here {
        line.style = Style::new().bg(palette::SELECTED_BG);
    }
    line
}
