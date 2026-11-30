//! The repo the TUI was last on: what it opens on when it isn't run
//! inside one. The TUI's own memory, a file beside the daemon's data;
//! nothing of nit's.

use std::fs;
use std::path::{Path, PathBuf};

use nit_api::repos::RepoInfo;

fn file(data_dir: &Path) -> PathBuf {
    data_dir.join("tui-last-repo")
}

/// The repo to open on: the one `dir` is inside (its checkout, or a
/// worktree in it), else the last one opened, else the first.
pub fn open_on(repos: &[RepoInfo], dir: &Path, data_dir: &Path) -> Option<String> {
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let inside = repos
        .iter()
        .filter(|repo| {
            let root = Path::new(&repo.path);
            let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
            dir.starts_with(root)
        })
        .max_by_key(|repo| repo.path.len());
    if let Some(repo) = inside {
        return Some(repo.name.clone());
    }
    let last = fs::read_to_string(file(data_dir)).unwrap_or_default();
    let last = repos.iter().find(|repo| repo.name == last.trim());
    last.or(repos.first()).map(|repo| repo.name.clone())
}

/// Remember `repo` as the one last opened. Forgetting is harmless, so a
/// write that fails is let go.
pub fn remember(repo: &str, data_dir: &Path) {
    let _ = fs::write(file(data_dir), repo);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(name: &str, path: &Path) -> RepoInfo {
        RepoInfo {
            name: name.to_string(),
            path: path.to_string_lossy().to_string(),
            created_at: String::new(),
        }
    }

    #[test]
    fn it_opens_on_the_repo_it_is_run_in_else_the_last_one_opened() {
        let home = tempfile::tempdir().unwrap();
        let (a, b) = (home.path().join("a"), home.path().join("b"));
        let worktree = b.join(".nit/fix/x");
        fs::create_dir_all(&worktree).unwrap();
        fs::create_dir_all(&a).unwrap();
        let repos = [repo("a", &a), repo("b", &b)];
        let data = home.path();

        assert_eq!(open_on(&repos, &worktree, data).as_deref(), Some("b"));
        assert_eq!(open_on(&repos, home.path(), data).as_deref(), Some("a"));
        remember("b", data);
        assert_eq!(open_on(&repos, home.path(), data).as_deref(), Some("b"));
        remember("gone", data);
        assert_eq!(open_on(&repos, home.path(), data).as_deref(), Some("a"));
    }
}
