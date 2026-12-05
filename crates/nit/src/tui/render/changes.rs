//! A diff's files: a list, or a tree of folders; each with what happened
//! to it, the lines it adds and removes, and the threads on it.

use nit_api::threads::{ThreadInfo, ThreadState};
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState};
use ratatui::Frame;

use super::diff::most_pressing;
use super::palette;
use super::tabs::{self, Tab};
use super::threads::whose;
use super::when::when;
use crate::tui::app::{App, ChangesPage, Conversation, DiffOf, Entry};
use crate::tui::diff::{FileDiff, FileStatus};

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let Some(page) = app.changes() else {
        return;
    };
    let changes = &page.changes;
    let threads = open_threads(app, page);
    let entries = changes.entries();
    // As wide as the widest name shown, for the counts to line up.
    let name = |entry: &Entry| match entry {
        Entry::File { index, depth } => {
            2 * depth
                + shown_name(&changes.files[*index], changes.tree)
                    .chars()
                    .count()
        }
        Entry::Dir { .. } => 0,
    };
    let width = entries.iter().map(name).max().unwrap_or(0);
    let mut items: Vec<ListItem> = entries
        .iter()
        .map(|entry| match entry {
            Entry::Dir { path, depth, open } => {
                let folder = path.rsplit('/').next().unwrap_or(path);
                let mark = if *open { "▾" } else { "▸" };
                ListItem::new(Line::styled(
                    format!("  {}{mark} {folder}/", "  ".repeat(*depth)),
                    Style::new().fg(palette::HUNK),
                ))
            }
            Entry::File { index, depth } => {
                let file = &changes.files[*index];
                let on: Vec<&ThreadInfo> = threads
                    .iter()
                    .copied()
                    .filter(|t| t.path.as_deref() == Some(file.path.as_str()))
                    .collect();
                ListItem::new(file_line(file, *depth, changes.tree, width, &on))
            }
        })
        .collect();
    if items.is_empty() {
        items.push(ListItem::new(Span::styled("  no changes", palette::DIM)));
    }
    let block = Block::bordered()
        .title(title(app, page))
        .title_bottom(bottom(app, page))
        .border_style(Style::new().fg(palette::FOCUSED));
    let list = List::new(items).block(block).highlight_style(
        Style::new()
            .bg(palette::SELECTED_BG)
            .add_modifier(Modifier::BOLD),
    );
    let selected = (!entries.is_empty()).then_some(changes.at);
    let mut state = ListState::default().with_selected(selected);
    frame.render_stateful_widget(list, area, &mut state);
}

/// The worker's open threads, for its own changes; none for a message's.
pub fn open_threads<'a>(app: &'a App, page: &ChangesPage) -> Vec<&'a ThreadInfo> {
    match (&page.of, app.worker()) {
        (DiffOf::Worker, Some(worker)) => app
            .feed
            .threads_of(worker)
            .filter(|t| !matches!(t.state, ThreadState::Resolved | ThreadState::Ignored))
            .collect(),
        _ => Vec::new(),
    }
}

/// Its path in a list; its name alone in a tree, under its folders.
fn shown_name(file: &FileDiff, tree: bool) -> &str {
    match tree {
        true => file.path.rsplit('/').next().unwrap_or(&file.path),
        false => &file.path,
    }
}

fn file_line(
    file: &FileDiff,
    depth: usize,
    tree: bool,
    width: usize,
    threads: &[&ThreadInfo],
) -> Line<'static> {
    let status = match file.status {
        FileStatus::Added => palette::thread(ThreadState::Answered),
        FileStatus::Deleted => palette::FAILED,
        FileStatus::Modified | FileStatus::Renamed => palette::HUNK,
    };
    let indent = "  ".repeat(depth);
    let name = shown_name(file, tree);
    let pad = width.saturating_sub(2 * depth + name.chars().count());
    let mut spans = vec![
        Span::raw(format!("  {indent}")),
        Span::styled(format!("{} ", file.status.letter()), status),
        Span::raw(format!("{name}{}", " ".repeat(pad))),
        Span::styled(
            format!("  +{}", file.added),
            palette::thread(ThreadState::Answered),
        ),
        Span::styled(format!(" -{}", file.removed), palette::FAILED),
    ];
    if let Some(state) = most_pressing(threads) {
        spans.push(Span::styled(
            format!("  ● {}", threads.len()),
            palette::thread(state),
        ));
    }
    Line::from(spans)
}

fn title(app: &App, page: &ChangesPage) -> Line<'static> {
    match &page.of {
        DiffOf::Worker => {
            let branch = app.worker().map_or("", |w| w.branch.as_str());
            tabs::title(branch, Tab::Changes)
        }
        DiffOf::Message(conversation) => Line::raw(format!(" {} ", by_message(app, conversation))),
    }
}

/// What it is: `4 files +40 -8 · main → now · snapshot 0123abc`, and the
/// review open on it.
pub fn bottom(app: &App, page: &ChangesPage) -> String {
    let changes = &page.changes;
    let short = |sha: &str| sha.chars().take(7).collect::<String>();
    let mut said = match &page.of {
        DiffOf::Worker => format!(
            " {} · {} → now · snapshot {} ",
            changes.summary(),
            changes.from,
            short(&changes.to)
        ),
        DiffOf::Message(conversation) => format!(
            " {} · {} ",
            changes.summary(),
            by_message(app, conversation)
        ),
    };
    let held = match &page.of {
        DiffOf::Worker => app
            .worker()
            .and_then(|w| app.reviews.get(&w.id))
            .map(|r| r.threads.len()),
        DiffOf::Message(_) => None,
    };
    if let Some(held) = held {
        said.push_str(&format!("· reviewing, {held} held "));
    }
    said
}

/// Whose changes these are: `what changed by agent's message, 2m ago`.
fn by_message(app: &App, conversation: &Conversation) -> String {
    let said = app
        .feed
        .thread(&conversation.thread)
        .and_then(|thread| thread.messages.get(conversation.at));
    match said {
        Some(message) => format!(
            "what changed by {}, {}",
            whose(message),
            when(&message.created_at)
        ),
        None => "since the last message, up to now".to_string(),
    }
}
