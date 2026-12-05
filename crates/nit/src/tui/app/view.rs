//! [`DiffView`] — a diff as you are looking at it: a file of a worker's
//! changes, or of what changed by one message of a thread; its threads
//! under the lines they are on; where the cursor is, and what is
//! selected.
//!
//! What is shown is [`Item`]s: the diff's rows, and after a row the
//! threads placed on it ([`Placed`]), each a heading and, unless folded,
//! its messages line by line. The cursor moves over all of them; a
//! selection is of the rows between.

use std::mem;
use std::ops::RangeInclusive;

use nit_api::threads::{Lines, ThreadInfo, ThreadState};
use ratatui::text::Span;

use super::anchor::{Anchor, AnchorError};
use crate::tui::diff::{Diff, Row, RowKind};
use crate::tui::highlight::Highlighter;

/// Where a thread is in the diff shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    /// On these lines of it: its own, or where they are now.
    Lines { start: u32, end: u32 },
    /// On the file.
    File,
    /// On lines that have changed or gone since it was written.
    Outdated,
}

/// A thread in the diff: where, and whether it is unfolded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inline {
    pub thread: ThreadInfo,
    pub placed: Placed,
    pub open: bool,
}

/// A line of the diff as shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Item {
    /// A row of the diff, by index.
    Row(usize),
    /// A thread's heading, by its place in the view's threads.
    Head(usize),
    /// Line `line` of message `message` of a thread.
    Said {
        thread: usize,
        message: usize,
        line: usize,
    },
}

pub struct DiffView {
    /// The snapshot it is to: what a line in it is numbered by, and what
    /// a comment on lines is written against.
    pub snapshot: String,
    /// What it is from: the base, or an earlier snapshot.
    pub from: String,
    pub diff: Diff,
    /// Each row's code, coloured.
    pub coloured: Vec<Vec<Span<'static>>>,
    /// The cursor, in [`DiffView::items`].
    pub cursor: usize,
    /// Where a selection started (`v`), if one is being made.
    pub mark: Option<usize>,
    /// The first item on screen.
    pub top: usize,
    threads: Vec<Inline>,
    items: Vec<Item>,
}

impl DiffView {
    pub fn new(snapshot: String, from: String, diff: &str, highlighter: &Highlighter) -> Self {
        let diff = Diff::parse(diff);
        let coloured = highlighter.rows(diff.rows());
        let items = (0..diff.rows().len()).map(Item::Row).collect();
        Self {
            snapshot,
            from,
            diff,
            coloured,
            cursor: 0,
            mark: None,
            top: 0,
            threads: Vec::new(),
            items,
        }
    }

    pub fn rows(&self) -> &[Row] {
        self.diff.rows()
    }

    pub fn items(&self) -> &[Item] {
        &self.items
    }

    pub fn threads(&self) -> &[Inline] {
        &self.threads
    }

    /// Show `placed` under their lines (or their file's header). Open
    /// threads are unfolded, closed ones folded; one already shown keeps
    /// how it was, and the cursor stays on what it was on.
    pub fn set_threads(&mut self, placed: Vec<(ThreadInfo, Placed)>) {
        let on = self
            .items
            .get(self.cursor)
            .copied()
            .map(|item| self.key(item));
        let was = mem::take(&mut self.threads);
        self.threads = placed
            .into_iter()
            .map(|(thread, placed)| {
                let open = match was.iter().find(|i| i.thread.id == thread.id) {
                    Some(before) => before.open,
                    None => !matches!(thread.state, ThreadState::Resolved | ThreadState::Ignored),
                };
                Inline {
                    thread,
                    placed,
                    open,
                }
            })
            .collect();
        self.lay_out();
        if let Some(key) = on {
            if let Some(at) = self.items.iter().position(|item| self.key(*item) == key) {
                self.cursor = at;
            }
        }
    }

    /// What an item is, to find it again in a new layout.
    fn key(&self, item: Item) -> (usize, Option<String>, Option<(usize, usize)>) {
        match item {
            Item::Row(row) => (row, None, None),
            Item::Head(at) => (usize::MAX, Some(self.threads[at].thread.id.clone()), None),
            Item::Said {
                thread,
                message,
                line,
            } => (
                usize::MAX,
                Some(self.threads[thread].thread.id.clone()),
                Some((message, line)),
            ),
        }
    }

    fn lay_out(&mut self) {
        let mut items = Vec::new();
        for row in 0..self.rows().len() {
            items.push(Item::Row(row));
            for (at, inline) in self.threads.iter().enumerate() {
                if self.after(inline) != Some(row) {
                    continue;
                }
                items.push(Item::Head(at));
                if !inline.open {
                    continue;
                }
                for (message, said) in inline.thread.messages.iter().enumerate() {
                    for line in 0..said.body.lines().count().max(1) {
                        items.push(Item::Said {
                            thread: at,
                            message,
                            line,
                        });
                    }
                }
            }
        }
        self.items = items;
        self.cursor = self.cursor.min(self.items.len().saturating_sub(1));
    }

    /// The row a thread is shown after: the last of its lines in the
    /// diff, else its file's header.
    fn after(&self, inline: &Inline) -> Option<usize> {
        let path = inline.thread.path.as_deref()?;
        let in_file = |row: &Row| row.path.as_deref() == Some(path);
        if let Placed::Lines { start, end } = inline.placed {
            let last = self.rows().iter().rposition(|row| {
                in_file(row) && row.is_line() && row.new.is_some_and(|n| (start..=end).contains(&n))
            });
            if last.is_some() {
                return last;
            }
        }
        self.rows()
            .iter()
            .position(|row| in_file(row) && matches!(row.kind, RowKind::File { .. }))
    }

    /// The threads on `row`: on its lines, or, on a file's header, those
    /// on the file or no longer on lines shown.
    pub fn on_row(&self, row: usize) -> impl Iterator<Item = &ThreadInfo> {
        let it = &self.rows()[row];
        self.threads.iter().filter_map(move |inline| {
            let path = inline.thread.path.as_deref()?;
            if it.path.as_deref() != Some(path) {
                return None;
            }
            let on = match (&it.kind, inline.placed) {
                (RowKind::Line(_), Placed::Lines { start, end }) => {
                    it.new.is_some_and(|n| (start..=end).contains(&n))
                }
                (RowKind::File { .. }, Placed::Lines { .. }) => {
                    // Its lines aren't in the diff: shown on the file.
                    self.after(inline).is_some_and(|at| at == row)
                }
                (RowKind::File { .. }, Placed::File | Placed::Outdated) => true,
                _ => false,
            };
            on.then_some(&inline.thread)
        })
    }

    /// The row an item is of: its own, or the one its thread is after.
    fn row_of_item(&self, at: usize) -> usize {
        match self.items.get(at) {
            Some(Item::Row(row)) => *row,
            Some(Item::Head(thread) | Item::Said { thread, .. }) => {
                self.after(&self.threads[*thread]).unwrap_or(0)
            }
            None => 0,
        }
    }

    /// The thread the cursor is in, and the message it is on, if any.
    pub fn thread_here(&self) -> Option<(&ThreadInfo, Option<usize>)> {
        match self.items.get(self.cursor)? {
            Item::Row(_) => None,
            Item::Head(at) => Some((&self.threads[*at].thread, None)),
            Item::Said {
                thread, message, ..
            } => Some((&self.threads[*thread].thread, Some(*message))),
        }
    }

    /// Fold or unfold the thread the cursor is on the heading of; whether
    /// it was on one.
    pub fn toggle_thread(&mut self) -> bool {
        let Some(Item::Head(at)) = self.items.get(self.cursor).copied() else {
            return false;
        };
        self.threads[at].open = !self.threads[at].open;
        self.lay_out();
        if let Some(head) = self.items.iter().position(|item| *item == Item::Head(at)) {
            self.cursor = head;
        }
        true
    }

    /// A newer look at the same worker: the cursor stays on the line it
    /// was on, if that line is still there.
    pub fn keep_place(&mut self, was: &DiffView) {
        let Some(row) = was.rows().get(was.row_of_item(was.cursor)) else {
            return;
        };
        let same = |other: &Row| {
            other.kind == row.kind
                && other.path == row.path
                && other.new == row.new
                && other.old == row.old
        };
        if let Some(at) = self.rows().iter().position(same) {
            self.to(at);
        }
    }

    pub fn move_by(&mut self, by: isize) {
        let last = self.items.len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(by).min(last);
    }

    /// The cursor on row `row` of the diff.
    pub fn to(&mut self, row: usize) {
        if let Some(at) = self.items.iter().position(|item| *item == Item::Row(row)) {
            self.cursor = at;
        }
    }

    /// Go to the next row after the cursor (or before it, `back`) that
    /// `is`; whether there was one.
    pub fn seek(&mut self, back: bool, is: impl Fn(&Row) -> bool) -> bool {
        let hits: Vec<bool> = self
            .items
            .iter()
            .map(|item| matches!(item, Item::Row(row) if is(&self.rows()[*row])))
            .collect();
        let found = if back {
            (0..self.cursor).rev().find(|&at| hits[at])
        } else {
            (self.cursor + 1..hits.len()).find(|&at| hits[at])
        };
        if let Some(at) = found {
            self.cursor = at;
        }
        found.is_some()
    }

    /// The selected rows, or the cursor's alone.
    pub fn selection(&self) -> RangeInclusive<usize> {
        let (a, b) = (
            self.row_of_item(self.mark.unwrap_or(self.cursor)),
            self.row_of_item(self.cursor),
        );
        a.min(b)..=a.max(b)
    }

    /// Whether item `at` is in the selection being made.
    pub fn selected(&self, at: usize) -> bool {
        let Some(mark) = self.mark else {
            return false;
        };
        (mark.min(self.cursor)..=mark.max(self.cursor)).contains(&at)
    }

    /// What a comment written now would be on: a file, or lines of one.
    pub fn anchor(&self) -> Result<Anchor, AnchorError> {
        let Some(rows) = self.rows().get(self.selection()) else {
            return Err(AnchorError::NoCode);
        };
        if let [row] = rows {
            match &row.kind {
                RowKind::File { .. } => {
                    return Ok(Anchor::File(row.path.clone().unwrap_or_default()))
                }
                RowKind::Hunk(_) => return Err(AnchorError::Hunk),
                RowKind::Line(_) => {}
            }
        }
        let code: Vec<&Row> = rows.iter().filter(|row| row.is_line()).collect();
        let Some(first) = code.first() else {
            return Err(AnchorError::NoCode);
        };
        if code.iter().any(|row| row.path != first.path) {
            return Err(AnchorError::Files);
        }
        let new: Vec<u32> = code.iter().filter_map(|row| row.new).collect();
        let (Some(&start), Some(&end)) = (new.iter().min(), new.iter().max()) else {
            return Err(AnchorError::Removed);
        };
        Ok(Anchor::Lines {
            path: first.path.clone().unwrap_or_default(),
            lines: Lines { start, end },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "\
diff --git a/a.rs b/a.rs
--- a/a.rs
+++ b/a.rs
@@ -1,3 +1,3 @@
 one
-two
+deux
 three
diff --git a/b.rs b/b.rs
--- a/b.rs
+++ b/b.rs
@@ -1 +1 @@
-x
+y
";

    fn view() -> DiffView {
        DiffView::new("s".into(), "main".into(), DIFF, &Highlighter::default())
    }

    /// Select from row `from` to row `to`.
    fn select(view: &mut DiffView, from: usize, to: usize) {
        view.to(from);
        view.mark = Some(view.cursor);
        view.to(to);
    }

    #[test]
    fn a_selection_of_code_is_a_comment_on_its_new_lines_whatever_was_removed_between() {
        let mut view = view();
        // Rows: 0 a.rs, 1 hunk, 2 one, 3 -two, 4 +deux, 5 three, 6 b.rs.
        select(&mut view, 2, 5);
        assert_eq!(
            view.anchor(),
            Ok(Anchor::Lines {
                path: "a.rs".into(),
                lines: Lines { start: 1, end: 3 }
            })
        );
        // Upwards is the same selection.
        select(&mut view, 5, 4);
        assert_eq!(
            view.anchor(),
            Ok(Anchor::Lines {
                path: "a.rs".into(),
                lines: Lines { start: 2, end: 3 }
            })
        );
    }

    #[test]
    fn a_file_s_header_is_a_comment_on_the_file() {
        let mut view = view();
        view.to(6);
        assert_eq!(view.anchor(), Ok(Anchor::File("b.rs".into())));
    }

    #[test]
    fn what_is_not_on_one_file_s_new_lines_cannot_be_commented_on_as_lines() {
        let mut view = view();
        view.to(3);
        assert_eq!(view.anchor(), Err(AnchorError::Removed));
        view.to(1);
        assert_eq!(view.anchor(), Err(AnchorError::Hunk));
        select(&mut view, 4, 9);
        assert_eq!(view.anchor(), Err(AnchorError::Files));
    }

    fn thread(id: &str, state: &str, lines: Option<(u32, u32)>, bodies: &[&str]) -> ThreadInfo {
        let messages: Vec<_> = bodies
            .iter()
            .map(|body| {
                serde_json::json!({
                    "author": "you", "body": body, "created_at": "",
                })
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "id": id, "repo": "app", "branch": "a", "path": "a.rs",
            "lines": lines.map(|(start, end)| serde_json::json!({ "start": start, "end": end })),
            "snapshot": "s", "state": state, "unread": false, "messages": messages,
            "created_at": "", "updated_at": "",
        }))
        .unwrap()
    }

    #[test]
    fn a_thread_is_shown_under_its_lines_unfolded_and_a_resolved_one_folded_until_opened() {
        let mut view = view();
        view.set_threads(vec![
            (
                thread("t", "answered", Some((2, 2)), &["why?", "because\nof this"]),
                Placed::Lines { start: 2, end: 2 },
            ),
            (thread("done", "resolved", None, &["fine"]), Placed::File),
        ]);
        let items = view.items();
        // The file's thread after its header; the line's after `+deux`.
        assert_eq!(items[0], Item::Row(0));
        assert_eq!(items[1], Item::Head(1), "folded: its heading alone");
        assert_eq!(items[2], Item::Row(1));
        let deux = items.iter().position(|i| *i == Item::Row(4)).unwrap();
        assert_eq!(items[deux + 1], Item::Head(0));
        let said: Vec<Item> = items[deux + 2..deux + 5].to_vec();
        assert_eq!(
            said,
            [
                Item::Said {
                    thread: 0,
                    message: 0,
                    line: 0
                },
                Item::Said {
                    thread: 0,
                    message: 1,
                    line: 0
                },
                Item::Said {
                    thread: 0,
                    message: 1,
                    line: 1
                },
            ]
        );
        assert_eq!(view.on_row(4).count(), 1);
        assert_eq!(view.on_row(0).count(), 1);

        // On a heading, enter unfolds it; the cursor stays on it.
        view.cursor = 1;
        assert!(view.toggle_thread());
        assert_eq!(
            view.items()[2],
            Item::Said {
                thread: 1,
                message: 0,
                line: 0
            }
        );
        assert_eq!(view.thread_here().map(|(t, _)| t.id.as_str()), Some("done"));
        // A comment from inside a thread is on the row it follows.
        view.cursor = deux + 4;
        assert_eq!(view.selection(), 4..=4);
    }

    #[test]
    fn a_thread_whose_lines_are_gone_is_on_its_file_and_a_newer_look_keeps_the_cursor() {
        let mut view = view();
        view.set_threads(vec![(
            thread("t", "pending", Some((9, 9)), &["here?"]),
            Placed::Outdated,
        )]);
        assert_eq!(view.items()[1], Item::Head(0));
        assert_eq!(view.on_row(0).count(), 1);

        let mut was = self::view();
        was.to(5);
        let mut now = self::view();
        now.keep_place(&was);
        assert_eq!(now.cursor, 5);
    }

    #[test]
    fn the_cursor_seeks_the_next_file_and_stops_at_the_last() {
        let mut view = view();
        let file = |row: &Row| matches!(row.kind, RowKind::File { .. });
        assert!(view.seek(false, file));
        assert_eq!(view.cursor, 6);
        assert!(!view.seek(false, file));
        assert!(view.seek(true, file));
        assert_eq!(view.cursor, 0);
    }
}
