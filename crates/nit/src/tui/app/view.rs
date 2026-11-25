//! [`WorkerView`] — one worker's diff as you are looking at it: which
//! snapshot, where the cursor is, what is selected.

use std::ops::RangeInclusive;

use nit_api::threads::{Lines, ThreadInfo};
use nit_api::worktrees::{WorktreeInfo, WorktreeSnapshotOutput};
use ratatui::text::Span;

use super::anchor::{Anchor, AnchorError};
use crate::tui::diff::{Diff, Row, RowKind};
use crate::tui::highlight::Highlighter;

pub struct WorkerView {
    pub repo: String,
    pub branch: String,
    /// The snapshot shown: what a line comment is written against.
    pub snapshot: String,
    /// What the diff is from: the base, or the snapshot it is since.
    pub from: String,
    /// Whether it is what changed since an earlier snapshot, rather than
    /// everything since the base.
    pub since: bool,
    pub diff: Diff,
    /// Each row's code, coloured.
    pub coloured: Vec<Vec<Span<'static>>>,
    pub cursor: usize,
    /// Where a selection started (`v`), if one is being made.
    pub mark: Option<usize>,
    /// The first row on screen.
    pub top: usize,
}

impl WorkerView {
    pub fn new(
        worker: &WorktreeInfo,
        snapshot: WorktreeSnapshotOutput,
        since: bool,
        highlighter: &Highlighter,
    ) -> Self {
        let diff = Diff::parse(&snapshot.diff);
        let coloured = highlighter.rows(diff.rows());
        Self {
            repo: worker.repo.clone(),
            branch: worker.branch.clone(),
            snapshot: snapshot.snapshot,
            from: snapshot.from,
            since,
            diff,
            coloured,
            cursor: 0,
            mark: None,
            top: 0,
        }
    }

    pub fn rows(&self) -> &[Row] {
        self.diff.rows()
    }

    /// A newer look at the same worker: the cursor stays on the line it
    /// was on, if that line is still there.
    pub fn keep_place(&mut self, was: &WorkerView) {
        let row = &was.rows()[was.cursor];
        let same = |other: &Row| {
            other.kind == row.kind
                && other.path == row.path
                && other.new == row.new
                && other.old == row.old
        };
        if let Some(at) = self.rows().iter().position(same) {
            self.cursor = at;
        }
    }

    pub fn move_by(&mut self, rows: isize) {
        let last = self.rows().len().saturating_sub(1);
        self.cursor = self.cursor.saturating_add_signed(rows).min(last);
    }

    pub fn to(&mut self, row: usize) {
        self.cursor = row.min(self.rows().len().saturating_sub(1));
    }

    /// Go to the next row after the cursor (or before it, `back`) that
    /// `is`; whether there was one.
    pub fn seek(&mut self, back: bool, is: impl Fn(&Row) -> bool) -> bool {
        let hits: Vec<bool> = self.rows().iter().map(is).collect();
        self.go(back, &hits)
    }

    /// Go to the next row with one of `threads` on it.
    pub fn seek_thread(&mut self, back: bool, threads: &[ThreadInfo]) -> bool {
        let hits: Vec<bool> = self
            .rows()
            .iter()
            .map(|row| threads.iter().any(|thread| self.is_on(row, thread)))
            .collect();
        self.go(back, &hits)
    }

    fn go(&mut self, back: bool, hits: &[bool]) -> bool {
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
        let mark = self.mark.unwrap_or(self.cursor);
        mark.min(self.cursor)..=mark.max(self.cursor)
    }

    /// What a comment written now would be on: the worker, a file, or
    /// lines of one.
    pub fn anchor(&self) -> Result<Anchor, AnchorError> {
        let rows = &self.rows()[self.selection()];
        if let [row] = rows {
            match &row.kind {
                RowKind::Worker => return Ok(Anchor::Worker),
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

    /// Whether `thread` is on `row`: a worker's on the worker row, a
    /// file's on its header, lines' on any row they include.
    ///
    /// Lines are numbers in the snapshot they were written against. In
    /// any other, the same numbers can be other code, so a thread from
    /// another snapshot is shown on its file's header instead: never on
    /// lines it is not about. (Following code as it moves is not built.)
    pub fn is_on(&self, row: &Row, thread: &ThreadInfo) -> bool {
        let lines = thread
            .lines
            .filter(|_| thread.snapshot.as_deref() == Some(self.snapshot.as_str()));
        match (&row.kind, &thread.path, lines) {
            (RowKind::Worker, None, _) => true,
            (RowKind::File { .. }, Some(path), None) => row.path.as_ref() == Some(path),
            (RowKind::Line(_), Some(path), Some(lines)) => {
                row.path.as_ref() == Some(path)
                    && row
                        .new
                        .is_some_and(|line| (lines.start..=lines.end).contains(&line))
            }
            _ => false,
        }
    }

    /// Where `thread` starts in this diff, if it is in it.
    pub fn row_of(&self, thread: &ThreadInfo) -> Option<usize> {
        self.rows().iter().position(|row| self.is_on(row, thread))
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

    fn view() -> WorkerView {
        let worker: WorktreeInfo = serde_json::from_value(serde_json::json!({
            "id": "w", "repo": "app", "branch": "a", "state": "running",
            "created_at": "", "updated_at": "",
        }))
        .unwrap();
        let snapshot = WorktreeSnapshotOutput {
            snapshot: "s".into(),
            from: "main".into(),
            diff: DIFF.into(),
        };
        WorkerView::new(&worker, snapshot, false, &Highlighter::default())
    }

    /// Select from row `from` to row `to`.
    fn select(view: &mut WorkerView, from: usize, to: usize) {
        view.cursor = from;
        view.mark = Some(from);
        view.cursor = to;
    }

    #[test]
    fn a_selection_of_code_is_a_comment_on_its_new_lines_whatever_was_removed_between() {
        let mut view = view();
        // Rows: 0 worker, 1 a.rs, 2 hunk, 3 one, 4 -two, 5 +deux, 6 three.
        select(&mut view, 3, 6);
        assert_eq!(
            view.anchor(),
            Ok(Anchor::Lines {
                path: "a.rs".into(),
                lines: Lines { start: 1, end: 3 }
            })
        );
        // Upwards is the same selection.
        select(&mut view, 6, 5);
        assert_eq!(
            view.anchor(),
            Ok(Anchor::Lines {
                path: "a.rs".into(),
                lines: Lines { start: 2, end: 3 }
            })
        );
    }

    #[test]
    fn the_worker_row_and_a_file_s_header_are_comments_on_them() {
        let mut view = view();
        assert_eq!(view.anchor(), Ok(Anchor::Worker));
        view.to(7);
        assert_eq!(view.anchor(), Ok(Anchor::File("b.rs".into())));
    }

    #[test]
    fn what_is_not_on_one_file_s_new_lines_cannot_be_commented_on_as_lines() {
        let mut view = view();
        view.to(4);
        assert_eq!(view.anchor(), Err(AnchorError::Removed));
        view.to(2);
        assert_eq!(view.anchor(), Err(AnchorError::Hunk));
        select(&mut view, 5, 10);
        assert_eq!(view.anchor(), Err(AnchorError::Files));
    }

    fn thread_on(snapshot: &str) -> ThreadInfo {
        serde_json::from_value(serde_json::json!({
            "id": "t", "repo": "app", "branch": "a", "path": "a.rs",
            "lines": { "start": 2, "end": 2 }, "snapshot": snapshot,
            "state": "answered", "unread": false, "messages": [],
            "created_at": "", "updated_at": "",
        }))
        .unwrap()
    }

    #[test]
    fn a_thread_on_lines_of_this_snapshot_is_on_those_lines() {
        let view = view();
        // Row 5 is `+deux`, line 2.
        assert_eq!(view.row_of(&thread_on("s")), Some(5));
    }

    #[test]
    fn a_thread_on_lines_of_another_snapshot_is_shown_on_its_file_not_on_other_code() {
        let view = view();
        assert_eq!(view.row_of(&thread_on("earlier")), Some(1));
    }

    #[test]
    fn a_newer_look_keeps_the_cursor_on_the_same_line() {
        let mut was = view();
        was.to(6);
        let mut now = view();
        now.keep_place(&was);
        assert_eq!(now.cursor, 6);
    }

    #[test]
    fn the_cursor_seeks_the_next_file_and_stops_at_the_last() {
        let mut view = view();
        let file = |row: &Row| matches!(row.kind, RowKind::File { .. });
        assert!(view.seek(false, file));
        assert_eq!(view.cursor, 1);
        assert!(view.seek(false, file));
        assert_eq!(view.cursor, 7);
        assert!(!view.seek(false, file));
        assert!(view.seek(true, file));
        assert_eq!(view.cursor, 1);
    }
}
