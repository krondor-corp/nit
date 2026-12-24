//! Drawing the TUI: the repo and the worker on the top line; below, the
//! workers, a worker's tabs (its threads, its steps, its changes, its
//! reviews), one thread
//! as a conversation, or one file's diff; a status line at the bottom.
//! Or, in place of the middle, the new-work screen; and the repo picker
//! over it.

mod changes;
mod conversation;
mod diff;
mod header;
mod new_work;
mod palette;
mod picker;
mod reviews;
mod steps;
mod tabs;
mod threads;
mod when;
mod workers;

use std::time::Instant;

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
        new_work::draw(frame, body, work, app);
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
            Page::Changes(page) if page.open.is_some() => diff::draw(frame, body, app),
            Page::Changes(_) => changes::draw(frame, body, app),
            Page::Steps(page) => steps::draw(frame, body, app, page),
            Page::Reviews(page) => reviews::draw(frame, body, app, page),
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
        ]);
        return frame.render_widget(Paragraph::new(line), area);
    }
    let reviewing = app
        .worker()
        .is_some_and(|worker| app.reviews.contains_key(&worker.id));
    let in_home = app.worker().is_some_and(|worker| worker.home_of.is_some());
    let hint = match (&app.new_work, &app.page) {
        (Some(_), _) => "enter start or open · a agent · d draft · u reread · esc back · ? help",
        (None, Page::Workers) => {
            "enter open · S new · o session · P PR · f refresh PR · D end · p repo · ? help"
        }
        (None, Page::Threads) if reviewing => {
            "enter open · c comment · s send review · X discard · tab steps · ? help"
        }
        (None, Page::Threads) => {
            "enter open · c comment · tab steps · P PR · f refresh PR · S new · ? help"
        }
        (None, Page::Thread(_)) => match app.thread().map(|t| t.state) {
            Some(ThreadState::Resolved | ThreadState::Ignored) => {
                "enter changes · c reply · esc back · ? help"
            }
            _ => "enter changes · c reply · x resolve · i ignore · esc back · ? help",
        },
        (None, Page::Steps(_)) => match app.thread() {
            Some(_) if in_home => "enter open · c reply · x resolve · tab threads · ? help",
            Some(_) => "enter open · c reply · x resolve · tab changes · ? help",
            None if in_home => "c comment · G latest · o session · tab threads · ? help",
            None => "c comment · G latest · o session · tab changes · ? help",
        },
        (None, Page::Reviews(page)) => match page.open {
            None => "enter open · tab threads · ? help",
            Some(_) => "enter open · c reply · esc reviews · ? help",
        },
        (None, Page::Changes(page)) => match (&page.of, page.open.is_some()) {
            (DiffOf::Worker, false) if reviewing => {
                "enter open · t tree · c comment · s send review · X discard · ? help"
            }
            (DiffOf::Worker, true) if reviewing => {
                "v select · c comment · s send review · X discard · ] [ file · ? help"
            }
            (DiffOf::Worker, false) => {
                "enter open · t tree · c comment · R review · tab reviews · ? help"
            }
            (DiffOf::Message(_), false) => {
                "enter open · t tree · c comment · r reply · esc back · ? help"
            }
            (DiffOf::Worker, true) => {
                "v select · c comment · R review · ] [ file · esc files · ? help"
            }
            (DiffOf::Message(_), true) => {
                "v select · c comment · r reply quoting it · ] [ file · esc files · ? help"
            }
        },
    };
    // What just happened has the line to itself while it is shown; the
    // keys come back after.
    let shown = app.status.shown(Instant::now());
    if !shown.is_empty() {
        let style = match app.status.failed {
            true => Style::new().fg(palette::FAILED),
            false => Style::new(),
        };
        return frame.render_widget(Paragraph::new(Span::styled(shown, style)), area);
    }
    let [_, keys] = Layout::horizontal([
        Constraint::Fill(1),
        // Its width on screen: `·` is one column, and two bytes.
        Constraint::Length(hint.chars().count() as u16),
    ])
    .areas(area);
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
        Paragraph::new(lines).block(Block::bordered().title(" keys ")),
        at,
    );
}

#[cfg(test)]
mod tests;
