//! A unified diff, as the daemon's `worktree_diff` gives it, read
//! into the rows the diff pane shows.
//!
//! Each file is a header row, then its hunks; every code row knows its
//! line numbers, so a selection of rows is a span of lines to comment on.

mod files;
mod row;

pub use files::{split, FileDiff, FileStatus};
pub use row::{Change, Row, RowKind};

/// A diff, read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    rows: Vec<Row>,
}

impl Diff {
    /// Read git's unified diff. What isn't a file, hunk or line of code
    /// (`index`, modes, `\ No newline at end of file`) is skipped.
    pub fn parse(text: &str) -> Self {
        let mut rows = Vec::new();
        // Where the current file's header row is, to count into it.
        let mut header: Option<usize> = None;
        let (mut old, mut new) = (0u32, 0u32);
        let mut in_hunk = false;
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("diff --git ") {
                header = Some(rows.len());
                in_hunk = false;
                rows.push(Row {
                    kind: RowKind::File {
                        added: 0,
                        removed: 0,
                    },
                    path: Some(git_path(rest)),
                    old: None,
                    new: None,
                    text: String::new(),
                });
                continue;
            }
            let Some(at) = header else { continue };
            if !in_hunk {
                // The file's own lines, before its first hunk.
                if let Some(to) = line
                    .strip_prefix("+++ b/")
                    .or_else(|| line.strip_prefix("rename to "))
                {
                    rows[at].path = Some(to.to_string());
                } else if let Some(from) = line.strip_prefix("--- a/") {
                    // A deleted file has `+++ /dev/null`: it is named by
                    // what it was.
                    rows[at].path = Some(from.to_string());
                }
            }
            if line.starts_with("@@") {
                let Some((o, n)) = hunk_starts(line) else {
                    continue;
                };
                (old, new) = (o, n);
                in_hunk = true;
                rows.push(Row {
                    kind: RowKind::Hunk(line.to_string()),
                    path: rows[at].path.clone(),
                    old: None,
                    new: None,
                    text: String::new(),
                });
                continue;
            }
            if !in_hunk {
                continue;
            }
            let (change, text) = match line.as_bytes().first() {
                Some(b'+') => (Change::Added, &line[1..]),
                Some(b'-') => (Change::Removed, &line[1..]),
                Some(b' ') => (Change::Context, &line[1..]),
                // An empty context line, from a tool that trims.
                None => (Change::Context, ""),
                _ => continue,
            };
            let (o, n) = match change {
                Change::Added => (None, Some(new)),
                Change::Removed => (Some(old), None),
                Change::Context => (Some(old), Some(new)),
            };
            if o.is_some() {
                old += 1;
            }
            if n.is_some() {
                new += 1;
            }
            if let RowKind::File { added, removed } = &mut rows[at].kind {
                match change {
                    Change::Added => *added += 1,
                    Change::Removed => *removed += 1,
                    Change::Context => {}
                }
            }
            rows.push(Row {
                kind: RowKind::Line(change),
                path: rows[at].path.clone(),
                old: o,
                new: n,
                text: text.to_string(),
            });
        }
        Self { rows }
    }

    pub fn rows(&self) -> &[Row] {
        &self.rows
    }

    /// The files in it, in order.
    pub fn files(&self) -> usize {
        self.rows
            .iter()
            .filter(|row| matches!(row.kind, RowKind::File { .. }))
            .count()
    }

    /// In brief: `src/lib.rs +1 -1`, `3 files +40 -8`, or `no changes`.
    pub fn summary(&self) -> String {
        let (mut added, mut removed, mut path) = (0, 0, None);
        for row in &self.rows {
            if let RowKind::File {
                added: a,
                removed: r,
            } = row.kind
            {
                added += a;
                removed += r;
                path = row.path.clone();
            }
        }
        match (self.files(), path) {
            (0, _) => "no changes".to_string(),
            (1, Some(path)) => format!("{path} +{added} -{removed}"),
            (n, _) => format!("{n} files +{added} -{removed}"),
        }
    }
}

/// The new path from `a/x b/y`, the rest of a `diff --git` line: a
/// stand-in until `+++` or `rename to` names it exactly (a path with a
/// space in it is ambiguous here).
fn git_path(rest: &str) -> String {
    match rest.rsplit_once(" b/") {
        Some((_, path)) => path.to_string(),
        None => rest.to_string(),
    }
}

/// The first old and new line numbers of `@@ -a,b +c,d @@`.
fn hunk_starts(line: &str) -> Option<(u32, u32)> {
    let mut words = line.split_whitespace().skip(1);
    let old = words.next()?.strip_prefix('-')?;
    let new = words.next()?.strip_prefix('+')?;
    let start = |range: &str| range.split(',').next()?.parse().ok();
    Some((start(old)?, start(new)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TWO_FILES: &str = "\
diff --git a/src/lib.rs b/src/lib.rs
index 1111111..2222222 100644
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,3 +1,4 @@ fn top()
 one
-two
+deux
+trois
 four
diff --git a/new.txt b/new.txt
new file mode 100644
index 0000000..3333333
--- /dev/null
+++ b/new.txt
@@ -0,0 +1 @@
+hello
\\ No newline at end of file
";

    fn numbers(diff: &Diff) -> Vec<(Option<u32>, Option<u32>, &str)> {
        diff.rows()
            .iter()
            .filter(|row| row.is_line())
            .map(|row| (row.old, row.new, row.text.as_str()))
            .collect()
    }

    #[test]
    fn every_line_of_code_knows_its_numbers_in_the_old_and_new_file() {
        let diff = Diff::parse(TWO_FILES);
        assert_eq!(
            numbers(&diff),
            [
                (Some(1), Some(1), "one"),
                (Some(2), None, "two"),
                (None, Some(2), "deux"),
                (None, Some(3), "trois"),
                (Some(3), Some(4), "four"),
                (None, Some(1), "hello"),
            ]
        );
    }

    #[test]
    fn each_file_comes_with_what_changed_in_it() {
        let diff = Diff::parse(TWO_FILES);
        let rows = diff.rows();
        assert_eq!(
            rows[0].kind,
            RowKind::File {
                added: 2,
                removed: 1
            }
        );
        assert_eq!(rows[0].path.as_deref(), Some("src/lib.rs"));
        assert_eq!(diff.summary(), "2 files +3 -1");
        assert_eq!(
            rows[1].kind,
            RowKind::Hunk("@@ -1,3 +1,4 @@ fn top()".into())
        );
        assert_eq!(diff.files(), 2);
        assert!(rows
            .iter()
            .rfind(|row| row.is_line())
            .is_some_and(|row| row.path.as_deref() == Some("new.txt")));
    }

    #[test]
    fn a_deleted_file_is_named_by_what_it_was_and_a_renamed_one_by_what_it_is() {
        let diff = Diff::parse(
            "\
diff --git a/old name.txt b/old name.txt
deleted file mode 100644
--- a/old name.txt
+++ /dev/null
@@ -1 +0,0 @@
-gone
diff --git a/from.rs b/to.rs
similarity index 100%
rename from from.rs
rename to to.rs
",
        );
        let paths: Vec<_> = diff
            .rows()
            .iter()
            .filter(|row| matches!(row.kind, RowKind::File { .. }))
            .map(|row| row.path.clone().unwrap())
            .collect();
        assert_eq!(paths, ["old name.txt", "to.rs"]);
    }

    #[test]
    fn nothing_changed_is_no_rows() {
        let diff = Diff::parse("");
        assert_eq!(diff.rows(), []);
        assert_eq!(diff.summary(), "no changes");
    }
}
