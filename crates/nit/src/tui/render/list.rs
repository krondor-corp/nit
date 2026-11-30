//! The left pane: the inbox, then the workers.

use nit_api::threads::{ThreadInfo, ThreadState};
use nit_api::worktrees::WorktreeInfo;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState};
use ratatui::Frame;

use super::palette;
use crate::tui::app::{App, Entry, Focus};
use crate::tui::feed::Feed;

pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let inbox = app.entries.iter().filter(|e| e.in_inbox()).count();
    let workers = app.entries.len() - inbox;
    let mut items = vec![heading(&format!("Inbox ({inbox})"))];
    if inbox == 0 {
        items.push(ListItem::new(Span::styled(
            "  nothing waiting",
            palette::DIM,
        )));
    }
    let mut selected = None;
    for (at, entry) in app.entries.iter().enumerate() {
        if !entry.in_inbox() && (at == 0 || app.entries[at - 1].in_inbox()) {
            items.push(heading(&format!("Workers ({workers})")));
        }
        if at == app.at {
            selected = Some(items.len());
        }
        items.push(ListItem::new(line(entry, &app.feed, app)));
    }
    if workers == 0 {
        items.push(heading("Workers (0)"));
        items.push(ListItem::new(Span::styled(
            "  none: S starts one",
            palette::DIM,
        )));
    }
    let border = match app.focus {
        Focus::List => Style::new().fg(palette::FOCUSED),
        Focus::Diff => Style::new().fg(palette::DIM),
    };
    let mut title = vec![Span::raw(format!(
        " {} ",
        app.repo.as_deref().unwrap_or("nit")
    ))];
    if let Some(repo) = &app.repo {
        let elsewhere = Entry::elsewhere(&app.feed, repo);
        if elsewhere > 0 {
            title.push(Span::styled(
                format!("● {elsewhere} in other repos (p) "),
                palette::WAITING,
            ));
        }
    }
    let list = List::new(items)
        .block(
            Block::bordered()
                .title(Line::from(title))
                .border_style(border),
        )
        .highlight_style(
            Style::new()
                .bg(palette::SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        );
    let mut state = ListState::default().with_selected(selected);
    frame.render_stateful_widget(list, area, &mut state);
}

fn heading(text: &str) -> ListItem<'static> {
    ListItem::new(Span::styled(
        text.to_string(),
        Style::new().add_modifier(Modifier::BOLD | Modifier::UNDERLINED),
    ))
}

fn line<'a>(entry: &Entry, feed: &'a Feed, app: &App) -> Line<'a> {
    match entry {
        Entry::Thread(id) => match feed.thread(id) {
            Some(thread) => thread_line(thread),
            None => Line::raw(""),
        },
        Entry::Stopped(id) | Entry::Worker(id) => match feed.worker(id) {
            Some(worker) => worker_line(worker, feed, app),
            None => Line::raw(""),
        },
    }
}

fn thread_line(thread: &ThreadInfo) -> Line<'_> {
    let on = match (&thread.path, thread.lines) {
        (Some(path), Some(lines)) => format!("{path}:{}", lines.start),
        (Some(path), None) => path.clone(),
        (None, _) => "the worker".to_string(),
    };
    Line::from(vec![
        Span::styled("● ", palette::thread(thread.state)),
        Span::raw(format!("{} ", thread.branch)),
        Span::styled(format!("{on} "), palette::DIM),
        Span::styled(thread.state.to_string(), palette::thread(thread.state)),
    ])
}

fn worker_line<'a>(worker: &'a WorktreeInfo, feed: &Feed, app: &App) -> Line<'a> {
    let reviewing = app.reviews.contains_key(&worker.id);
    let open = feed
        .threads_of(worker)
        .filter(|t| !matches!(t.state, ThreadState::Resolved | ThreadState::Ignored))
        .count();
    let doing = match &worker.activity {
        Some(activity) => format!("{} · {activity}", worker.state),
        None => worker.state.to_string(),
    };
    let mut spans = vec![
        Span::styled("● ", palette::worker(worker.state)),
        Span::raw(match &app.repo {
            Some(_) => format!("{} ", worker.branch),
            None => format!("{}/{} ", worker.repo, worker.branch),
        }),
        Span::styled(doing, palette::DIM),
    ];
    if open > 0 {
        spans.push(Span::styled(
            format!(" {open} open"),
            palette::thread(ThreadState::Delivered),
        ));
    }
    if reviewing {
        spans.push(Span::styled(" reviewing", palette::FOCUSED));
    }
    Line::from(spans)
}
