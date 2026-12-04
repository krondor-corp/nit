//! [`FileDiff`] — a diff split by file: what each file's change is
//! (added, modified, deleted, renamed), how many lines it adds and
//! removes, and its own part of the diff, to be shown on its own.

use super::{Diff, RowKind};

/// What happened to a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileStatus {
    Added,
    Modified,
    Deleted,
    Renamed,
}

impl FileStatus {
    pub const fn letter(self) -> char {
        match self {
            FileStatus::Added => 'A',
            FileStatus::Modified => 'M',
            FileStatus::Deleted => 'D',
            FileStatus::Renamed => 'R',
        }
    }
}

/// One file's part of a diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileDiff {
    pub path: String,
    pub status: FileStatus,
    pub added: usize,
    pub removed: usize,
    /// Its part of the unified diff, from its `diff --git` line.
    pub text: String,
}

/// `text`, a unified diff, one part per file, in its order.
pub fn split(text: &str) -> Vec<FileDiff> {
    let mut parts: Vec<String> = Vec::new();
    for line in text.split_inclusive('\n') {
        match parts.last_mut() {
            Some(part) if !line.starts_with("diff --git ") => part.push_str(line),
            _ if line.starts_with("diff --git ") => parts.push(line.to_string()),
            // Before the first file: nothing of any file's.
            _ => {}
        }
    }
    parts
        .into_iter()
        .filter_map(|text| {
            let read = Diff::parse(&text);
            let header = read.rows().first()?;
            let RowKind::File { added, removed } = header.kind else {
                return None;
            };
            let path = header.path.clone()?;
            Some(FileDiff {
                status: status(&text),
                path,
                added,
                removed,
                text,
            })
        })
        .collect()
}

/// From the file's lines before its first hunk.
fn status(text: &str) -> FileStatus {
    for line in text.lines().take_while(|line| !line.starts_with("@@")) {
        if line.starts_with("new file mode") {
            return FileStatus::Added;
        }
        if line.starts_with("deleted file mode") {
            return FileStatus::Deleted;
        }
        if line.starts_with("rename from") {
            return FileStatus::Renamed;
        }
    }
    FileStatus::Modified
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "\
diff --git a/src/lib.rs b/src/lib.rs
index 1..2 100644
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1 +1,2 @@
-x
+y
+z
diff --git a/src/new.rs b/src/new.rs
new file mode 100644
--- /dev/null
+++ b/src/new.rs
@@ -0,0 +1 @@
+fn new() {}
diff --git a/old.rs b/old.rs
deleted file mode 100644
--- a/old.rs
+++ /dev/null
@@ -1 +0,0 @@
-fn old() {}
diff --git a/a.rs b/b.rs
similarity index 100%
rename from a.rs
rename to b.rs
";

    #[test]
    fn a_diff_splits_into_its_files_each_with_what_happened_to_it() {
        let files = split(DIFF);
        let seen: Vec<(&str, char, usize, usize)> = files
            .iter()
            .map(|f| (f.path.as_str(), f.status.letter(), f.added, f.removed))
            .collect();
        assert_eq!(
            seen,
            [
                ("src/lib.rs", 'M', 2, 1),
                ("src/new.rs", 'A', 1, 0),
                ("old.rs", 'D', 0, 1),
                ("b.rs", 'R', 0, 0),
            ]
        );
        // Each part is the file's alone.
        assert!(files[0].text.starts_with("diff --git a/src/lib.rs"));
        assert!(!files[0].text.contains("new.rs"));
        assert_eq!(split(""), []);
    }
}
