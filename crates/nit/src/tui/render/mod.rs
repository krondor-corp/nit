//! Drawing the TUI: the list on the left; the diff, then the thread
//! under its cursor, on the right; a status line under both.

mod diff;
mod list;
mod palette;
mod thread;
mod when;

use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};
use ratatui::Frame;

use crate::tui::app::{App, Focus};
use crate::tui::keys::HELP;

pub fn draw(frame: &mut Frame, app: &mut App) {
    let [body, status] =
        Layout::vertical([Constraint::Fill(1), Constraint::Length(1)]).areas(frame.area());
    let [left, right] =
        Layout::horizontal([Constraint::Percentage(28), Constraint::Fill(1)]).areas(body);
    let [middle, bottom] =
        Layout::vertical([Constraint::Fill(1), Constraint::Percentage(30)]).areas(right);
    list::draw(frame, left, app);
    diff::draw(frame, middle, app);
    thread::draw(frame, bottom, app);
    draw_status(frame, status, app);
    if app.help {
        draw_help(frame, body);
    }
}

fn draw_status(frame: &mut Frame, area: Rect, app: &App) {
    let hint = match app.focus {
        Focus::List => "enter open · tab diff · o session · R review · ? help · q quit",
        Focus::Diff => "v select · c comment · ] file · n thread · s since · ? help",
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
mod tests {
    use ratatui::backend::TestBackend;
    use ratatui::Terminal;
    use serde_json::json;

    use super::*;
    use crate::cli::client::Client;
    use crate::tui::app::WorkerView;
    use crate::tui::feed::Feed;
    use crate::tui::highlight::Highlighter;

    const DIFF: &str = "\
diff --git a/src/lib.rs b/src/lib.rs
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,2 +1,2 @@
 fn one() {}
-fn two() {}
+fn deux() {}
";

    /// A worker `app/a` with an answered thread on line 2 of its diff.
    fn app() -> App {
        let worker = json!({
            "id": "w1", "repo": "app", "branch": "a", "state": "running",
            "activity": "idle", "path": "/tmp/a", "created_at": "", "updated_at": "",
        });
        let thread = json!({
            "id": "t1", "repo": "app", "branch": "a", "worktree": "w1",
            "path": "src/lib.rs", "lines": { "start": 2, "end": 2 }, "snapshot": "0123456789abcdef",
            "quote": "fn deux() {}", "state": "answered", "unread": true,
            "messages": [
                { "author": "you", "body": "why deux?", "created_at": "2026-11-24T10:00:00Z" },
                { "author": "agent", "body": "it is French", "created_at": "2026-11-24T10:01:00Z" },
            ],
            "created_at": "", "updated_at": "",
        });
        let feed = Feed {
            workers: vec![serde_json::from_value(worker.clone()).unwrap()],
            inbox: serde_json::from_value(json!({ "threads": [thread.clone()], "stopped": [] }))
                .unwrap(),
            threads: vec![serde_json::from_value(thread).unwrap()],
        };
        // Nothing is called: a client of no daemon will do.
        let mut app = App::new(Client::new("/nowhere".as_ref()), feed);
        let snapshot = serde_json::from_value(json!({
            "snapshot": "0123456789abcdef", "from": "main", "diff": DIFF,
        }))
        .unwrap();
        let view = WorkerView::new(
            &serde_json::from_value(worker).unwrap(),
            snapshot,
            false,
            &Highlighter::default(),
        );
        app.views.insert("w1".into(), view);
        app
    }

    fn screen(app: &mut App) -> String {
        let mut terminal = Terminal::new(TestBackend::new(120, 30)).unwrap();
        terminal.draw(|frame| draw(frame, app)).unwrap();
        let buffer = terminal.backend().buffer();
        let width = buffer.area.width as usize;
        let cells: Vec<&str> = buffer.content.iter().map(|cell| cell.symbol()).collect();
        cells
            .chunks(width)
            .map(|row| row.concat())
            .collect::<Vec<_>>()
            .join("\n")
    }

    #[test]
    fn the_inbox_comes_before_the_workers_and_the_diff_shows_the_snapshot_it_is_of() {
        let shown = screen(&mut app());
        let inbox = shown.find("Inbox (1)").expect(&shown);
        let workers = shown.find("Workers (1)").expect(&shown);
        assert!(inbox < workers, "{shown}");
        assert!(
            shown.contains("app/a · 1 files from main · snapshot 0123456"),
            "{shown}"
        );
        assert!(shown.contains("▾ src/lib.rs  +1 -1"), "{shown}");
        assert!(shown.contains("fn deux() {}"), "{shown}");
    }

    #[test]
    fn on_a_line_with_a_thread_the_bottom_pane_shows_everything_said_in_it() {
        let mut app = app();
        app.focus = Focus::Diff;
        // Rows: worker, file, hunk, one, -two, +deux.
        app.views.get_mut("w1").unwrap().to(5);
        let shown = screen(&mut app);
        assert!(
            shown.contains("thread 1/1 · answered · src/lib.rs:2"),
            "{shown}"
        );
        assert!(
            shown.contains("why deux?") && shown.contains("it is French"),
            "{shown}"
        );
        // And the line is marked in the diff.
        let marked = shown.lines().find(|line| line.contains("+ fn deux"));
        assert!(marked.is_some_and(|line| line.contains('●')), "{shown}");
    }

    #[test]
    fn on_a_line_with_none_the_bottom_pane_lists_the_worker_s_threads() {
        let mut app = app();
        app.focus = Focus::Diff;
        app.views.get_mut("w1").unwrap().to(3);
        let shown = screen(&mut app);
        assert!(shown.contains("answered  src/lib.rs:2"), "{shown}");
        assert!(shown.contains("it is French"), "{shown}");
    }
}
