//! [`Changes`] — a diff as a list of its files: flat, in the diff's
//! order, or as a tree of folders that open and close. The cursor is on
//! a file (or a folder); `enter` opens a file's own diff.

use std::collections::BTreeSet;

use crate::tui::diff::{split, FileDiff};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    /// The snapshot it is to.
    pub to: String,
    /// What it is from: the base, or an earlier snapshot.
    pub from: String,
    pub files: Vec<FileDiff>,
    /// The cursor, in [`Changes::entries`].
    pub at: usize,
    /// Whether it is shown as a tree.
    pub tree: bool,
    /// The tree's closed folders, by path.
    closed: BTreeSet<String>,
}

/// A line of the list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// A folder of the tree, `depth` deep.
    Dir {
        path: String,
        depth: usize,
        open: bool,
    },
    /// A file, by its place in `files`; `depth` deep in the tree (0 in
    /// the list).
    File { index: usize, depth: usize },
}

impl Changes {
    pub fn new(to: String, from: String, diff: &str) -> Self {
        Self {
            to,
            from,
            files: split(diff),
            at: 0,
            tree: false,
            closed: BTreeSet::new(),
        }
    }

    /// What is listed: every file; or, as a tree, the folders and the
    /// files in the open ones.
    pub fn entries(&self) -> Vec<Entry> {
        if !self.tree {
            return (0..self.files.len())
                .map(|index| Entry::File { index, depth: 0 })
                .collect();
        }
        let mut entries = Vec::new();
        // The folders the last file was in, outermost first.
        let mut open: Vec<String> = Vec::new();
        for index in self.in_tree_order() {
            let dirs = folders(&self.files[index].path);
            let shared = open.iter().zip(&dirs).take_while(|(a, b)| a == b).count();
            open.truncate(shared);
            for (depth, dir) in dirs.iter().enumerate().skip(shared) {
                if !self.hidden(dir) {
                    entries.push(Entry::Dir {
                        path: dir.clone(),
                        depth,
                        open: !self.closed.contains(dir),
                    });
                }
                open.push(dir.clone());
            }
            if !dirs.iter().any(|dir| self.closed.contains(dir)) {
                entries.push(Entry::File {
                    index,
                    depth: dirs.len(),
                });
            }
        }
        entries
    }

    /// The files in the order they are shown: the diff's, or by path in
    /// a tree.
    pub fn in_order(&self) -> Vec<usize> {
        match self.tree {
            true => self.in_tree_order(),
            false => (0..self.files.len()).collect(),
        }
    }

    fn in_tree_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.files.len()).collect();
        // At each level, folders before files, then by name: as a tree
        // draws them.
        order.sort_by_cached_key(|&i| {
            let path = &self.files[i].path;
            let mut key: Vec<(bool, &str)> = path.split('/').map(|dir| (false, dir)).collect();
            if let Some(name) = key.last_mut() {
                name.0 = true;
            }
            key
        });
        order
    }

    /// Whether `dir` is inside a closed folder.
    fn hidden(&self, dir: &str) -> bool {
        folders(dir).iter().any(|outer| self.closed.contains(outer))
    }

    pub fn move_by(&mut self, rows: isize) {
        let last = self.entries().len().saturating_sub(1);
        self.at = self.at.saturating_add_signed(rows).min(last);
    }

    /// The file under the cursor, if it is on one.
    pub fn file(&self) -> Option<usize> {
        match self.entries().get(self.at) {
            Some(Entry::File { index, .. }) => Some(*index),
            _ => None,
        }
    }

    /// Open or close the folder under the cursor; whether it was on one.
    pub fn toggle_dir(&mut self) -> bool {
        let Some(Entry::Dir { path, .. }) = self.entries().get(self.at).cloned() else {
            return false;
        };
        if !self.closed.remove(&path) {
            self.closed.insert(path);
        }
        true
    }

    /// A list, or a tree: the cursor stays on its file.
    pub fn toggle_tree(&mut self) {
        let on = self.file();
        self.tree = !self.tree;
        self.at = 0;
        if let Some(index) = on {
            self.point_at(index);
        }
    }

    /// The cursor on file `index`, opening the folders it is in.
    pub fn point_at(&mut self, index: usize) {
        for dir in folders(&self.files[index].path) {
            self.closed.remove(&dir);
        }
        let found = self
            .entries()
            .iter()
            .position(|entry| matches!(entry, Entry::File { index: i, .. } if *i == index));
        if let Some(at) = found {
            self.at = at;
        }
    }

    /// The file after `index` as shown (before it, `back`).
    pub fn beside(&self, index: usize, back: bool) -> Option<usize> {
        let order = self.in_order();
        let at = order.iter().position(|&i| i == index)?;
        match back {
            true => at.checked_sub(1).map(|at| order[at]),
            false => order.get(at + 1).copied(),
        }
    }

    /// The file at `path`, if it is in it.
    pub fn index_of(&self, path: &str) -> Option<usize> {
        self.files.iter().position(|file| file.path == path)
    }

    /// A newer look at the same diff: shown the same way, the same
    /// folders closed, the cursor on the same file if it is still there.
    pub fn keep_place(&mut self, was: &Changes) {
        self.tree = was.tree;
        self.closed = was.closed.clone();
        let on = was.file().map(|index| was.files[index].path.as_str());
        if let Some(index) = on.and_then(|path| self.index_of(path)) {
            self.point_at(index);
        } else {
            self.at = was.at.min(self.entries().len().saturating_sub(1));
        }
    }

    /// In brief: `4 files +40 -8`, or `no changes`.
    pub fn summary(&self) -> String {
        let added: usize = self.files.iter().map(|f| f.added).sum();
        let removed: usize = self.files.iter().map(|f| f.removed).sum();
        match self.files.len() {
            0 => "no changes".to_string(),
            1 => format!("1 file +{added} -{removed}"),
            n => format!("{n} files +{added} -{removed}"),
        }
    }
}

/// The folders `path` is in, outermost first: `a/b/c.rs` is in `a` and
/// `a/b`.
fn folders(path: &str) -> Vec<String> {
    let mut dirs = Vec::new();
    for (at, c) in path.char_indices() {
        if c == '/' {
            dirs.push(path[..at].to_string());
        }
    }
    dirs
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(path: &str) -> String {
        format!("diff --git a/{path} b/{path}\n--- a/{path}\n+++ b/{path}\n@@ -1 +1 @@\n-x\n+y\n")
    }

    fn changes(paths: &[&str]) -> Changes {
        let diff: String = paths.iter().map(|p| file(p)).collect();
        Changes::new("s".into(), "main".into(), &diff)
    }

    /// The entries as `name` (a file, indented) or `name/` (a folder).
    fn shown(changes: &Changes) -> Vec<String> {
        changes
            .entries()
            .iter()
            .map(|entry| match entry {
                Entry::Dir { path, depth, open } => {
                    let name = path.rsplit('/').next().unwrap();
                    let mark = if *open { "▾" } else { "▸" };
                    format!("{}{mark}{name}/", "  ".repeat(*depth))
                }
                Entry::File { index, depth } => {
                    let path = &changes.files[*index].path;
                    let name = match changes.tree {
                        true => path.rsplit('/').next().unwrap(),
                        false => path.as_str(),
                    };
                    format!("{}{name}", "  ".repeat(*depth))
                }
            })
            .collect()
    }

    #[test]
    fn files_are_a_list_in_the_diff_s_order_or_a_tree_of_folders() {
        let mut changes = changes(&["Cargo.toml", "src/a/x.rs", "src/b.rs", "src/a/y.rs"]);
        assert_eq!(
            shown(&changes),
            ["Cargo.toml", "src/a/x.rs", "src/b.rs", "src/a/y.rs"]
        );
        changes.toggle_tree();
        assert_eq!(
            shown(&changes),
            [
                "▾src/",
                "  ▾a/",
                "    x.rs",
                "    y.rs",
                "  b.rs",
                "Cargo.toml"
            ]
        );
    }

    #[test]
    fn a_closed_folder_hides_what_is_in_it_and_the_cursor_follows_its_file_between_views() {
        let mut changes = changes(&["src/a/x.rs", "src/b.rs", "z.rs"]);
        changes.toggle_tree();
        changes.at = 1; // a/
        assert!(changes.toggle_dir());
        assert_eq!(shown(&changes), ["▾src/", "  ▸a/", "  b.rs", "z.rs"]);
        assert_eq!(changes.file(), None);

        changes.at = 2; // b.rs
        changes.toggle_tree();
        assert_eq!(changes.file(), Some(1));
        assert_eq!(changes.at, 1);
        // Back to the tree, on x.rs: its folder opens to show it.
        changes.at = 0;
        changes.toggle_tree();
        assert_eq!(shown(&changes)[2], "    x.rs");
        assert_eq!(changes.file(), Some(0));
    }

    #[test]
    fn the_next_file_is_the_next_one_shown_and_a_newer_look_keeps_the_cursor_on_its_file() {
        let mut changes = changes(&["z.rs", "a/x.rs"]);
        assert_eq!(changes.beside(0, false), Some(1));
        changes.toggle_tree();
        assert_eq!(changes.beside(1, false), Some(0));
        assert_eq!(changes.beside(0, false), None);

        changes.point_at(0);
        let mut newer = self::changes(&["new.rs", "z.rs", "a/x.rs"]);
        newer.keep_place(&changes);
        assert!(newer.tree);
        assert_eq!(newer.file(), Some(1));
        assert_eq!(newer.summary(), "3 files +3 -3");
    }
}
