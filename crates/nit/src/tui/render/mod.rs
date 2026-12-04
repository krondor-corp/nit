//! Drawing the TUI: the repo and its workers as tabs on the top line;
//! below, the worker's threads, one thread as a conversation, or a diff;
//! a status line at the bottom. Or, in place of the middle, the new-work
//! screen; and the repo picker over it.

mod conversation;
mod diff;
mod header;
mod new_work;
mod palette;
mod picker;
mod threads;
mod when;
mod workers;

use nit_api::threads::ThreadState;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use ratatui::Frame;

use crate::tui::app::{App, DiffOf, Doing, Page};
use crate::tui::keys::HELP;

pub fn draw(frame: &mut Frame, app: &mut App) {
    let [top, body, status] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Fill(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    header::draw(frame, top, app);
    draw_status(frame, status, app);
    if let Some(work) = &app.new_work {
        new_work::draw(frame, body, work);
    } else {
        match &app.page {
            Page::Workers => workers::draw(frame, body, app),
            Page::Threads => threads::draw(frame, body, app),
            Page::Thread(conversation) => {
                if let Some(thread) = app.feed.thread(&conversation.thread) {
                    let doing = Doing::of(thread, app.worker());
                    conversation::draw(frame, body, conversation, thread, doing);
                }
            }
            Page::Diff(_) => diff::draw(frame, body, app),
        }
    }
    if let Some(picker) = &app.picker {
        picker::draw(frame, body, app, picker);
    }
    if app.help {
        draw_help(frame, body);
    }
}

fn draw_status(frame: &mut Frame, area: Rect, app: &App) {
    if let Some(branch) = app.new_work.as_ref().and_then(|w| w.branch.as_ref()) {
        let line = Line::from(vec![
            Span::styled("branch: ", palette::FOCUSED),
            Span::raw(branch.as_str()),
            Span::styled("▏", palette::FOCUSED),
            Span::styled(
                "   enter: what it's to do, in your editor · esc",
                palette::DIM,
            ),
        ]);
        return frame.render_widget(Paragraph::new(line), area);
    }
    let hint = match (&app.new_work, &app.page) {
        (Some(_), _) => "enter start · a agent · d draft · u reread · esc back · ? help",
        (None, Page::Workers) => "enter open · S new · o session · P PR · p repo · ? help",
        (None, Page::Threads) => {
            "enter open · c new thread · d diff · P PR · tab worker · p repo · S new · ? help"
        }
        (None, Page::Thread(_)) => match app.thread().map(|t| t.state) {
            Some(ThreadState::Resolved | ThreadState::Ignored) => {
                "enter changes · c reply · esc back · ? help"
            }
            _ => "enter changes · c reply · x resolve · esc back · ? help",
        },
        (None, Page::Diff(page)) => match page.of {
            DiffOf::Worker => "v select · c new thread · R review · ] file · esc back · ? help",
            DiffOf::Message(_) => "v select · c reply quoting it · ] file · esc back · ? help",
        },
    };
    let [said, keys] =
        Layout::horizontal([Constraint::Fill(1), Constraint::Length(hint.len() as u16)])
            .areas(area);
    let style = match app.status.failed {
        true => Style::new().fg(palette::FAILED),
        false => Style::new(),
    };
    frame.render_widget(
        Paragraph::new(Span::styled(app.status.text.as_str(), style)),
        said,
    );
    frame.render_widget(Paragraph::new(Span::styled(hint, palette::DIM)), keys);
}

fn draw_help(frame: &mut Frame, area: Rect) {
    let width = 68.min(area.width);
    let height = (HELP.len() as u16 + 2).min(area.height);
    let at = Rect {
        x: area.x + (area.width - width) / 2,
        y: area.y + (area.height - height) / 2,
        width,
        height,
    };
    let lines: Vec<Line> = HELP
        .iter()
        .map(|(keys, what)| {
            Line::from(vec![
                Span::styled(
                    format!(" {keys:<15}"),
                    Style::new().add_modifier(Modifier::BOLD),
                ),
                Span::raw(*what),
            ])
        })
        .collect();
    frame.render_widget(Clear, at);
    frame.render_widget(
        Paragraph::new(lines).block(Block::bordered().title(" keys · any key closes ")),
        at,
    );
}

#[cfg(test)]
mod tests;
