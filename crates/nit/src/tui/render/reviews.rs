//! A worker's reviews tab: each review, the newest first, with how many
//! comments it holds and where they are now; or one opened, its threads.

use nit_api::reviews::{ReviewInfo, ReviewState};
use nit_api::threads::ThreadInfo;
use nit_api::worktrees::WorktreeInfo;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState};
use ratatui::Frame;

use super::palette;
use super::tabs::{self, Tab};
use super::threads::{line, on, ON_WIDTH};
use super::when::when;
use crate::tui::app::{App, Doing, Group, ReviewsPage};

pub fn draw(frame: &mut Frame, area: Rect, app: &App, page: &ReviewsPage) {
    let worker = app.worker();
    let threads_of = |review: &ReviewInfo| -> Vec<&ThreadInfo> {
        review
            .threads
            .iter()
            .filter_map(|id| app.feed.thread(id))
            .collect()
    };
    let (title, items, at): (Line, Vec<ListItem>, usize) = match page.opened() {
        Some(review) => {
            let threads = threads_of(review);
            let width = threads
                .iter()
                .map(|t| on(t).chars().count())
                .max()
                .unwrap_or(0)
                .min(ON_WIDTH);
            let items = threads
                .iter()
                .map(|t| ListItem::new(line(t, Doing::of(t, worker), width)))
                .collect();
            (
                Line::raw(format!(" review {} ", sent(review))),
                items,
                page.thread_at,
            )
        }
        None => {
            let branch = worker.map_or("", |w| w.branch.as_str());
            let items = page
                .reviews
                .iter()
                .map(|review| ListItem::new(review_line(review, &threads_of(review), worker)))
                .collect();
            (tabs::title(branch, Tab::Reviews), items, page.at)
        }
    };
    let mut items = items;
    let empty = items.is_empty();
    if empty {
        items.push(ListItem::new(Span::styled(
            "  no reviews yet",
            palette::DIM,
        )));
    }
    let list = List::new(items)
        .block(
            Block::bordered()
                .title(title)
                .border_style(Style::new().fg(palette::FOCUSED)),
        )
        .highlight_style(
            Style::new()
                .bg(palette::SELECTED_BG)
                .add_modifier(Modifier::BOLD),
        );
    let mut state = ListState::default().with_selected((!empty).then_some(at));
    frame.render_stateful_widget(list, area, &mut state);
}

/// `sent Dec 04 18:40`, or `open` for the one being written.
fn sent(review: &ReviewInfo) -> String {
    match (review.state, &review.sent_at) {
        (ReviewState::Sent, Some(at)) => format!("sent {}", when(at)),
        (ReviewState::Sent, None) => "sent".to_string(),
        _ => "open, being written".to_string(),
    }
}

/// `● sent Dec 04 18:40 · 3 comments · 2 ready · 1 resolved`.
fn review_line(
    review: &ReviewInfo,
    threads: &[&ThreadInfo],
    worker: Option<&WorktreeInfo>,
) -> Line<'static> {
    let comments = match review.threads.len() {
        1 => "1 comment".to_string(),
        n => format!("{n} comments"),
    };
    let mut spans = vec![
        Span::styled("● ", palette::FOCUSED),
        Span::raw(sent(review)),
        Span::styled(format!(" · {comments}"), palette::DIM),
    ];
    for group in [Group::Ready, Group::Working, Group::Resolved] {
        let n = threads
            .iter()
            .filter(|t| Group::of(Doing::of(t, worker)) == group)
            .count();
        if n > 0 && review.state == ReviewState::Sent {
            spans.push(Span::styled(
                format!(" · {n} {}", group.as_str()),
                palette::DIM,
            ));
        }
    }
    Line::from(spans)
}
