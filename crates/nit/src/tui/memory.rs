//! [`Memory`] — where the TUI was: the repo it was last on, and the
//! worker it was last on in each. Its own file, `tui.json` beside the
//! daemon's data; nothing of nit's. Forgetting is harmless: a file that
//! can't be read is none, and one that can't be written is let go.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use nit_api::repos::RepoInfo;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Remembered {
    /// The repo it was last on.
    repo: Option<String>,
    /// For each repo, the branch of the worker it was last on.
    workers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Default)]
pub struct Memory {
    /// Where it is kept; `None` keeps it in memory only.
    file: Option<PathBuf>,
    remembered: Remembered,
}

impl Memory {
    /// What was kept in `data_dir`.
    pub fn load(data_dir: &Path) -> Self {
        let file = data_dir.join("tui.json");
        let remembered = fs::read_to_string(&file)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            file: Some(file),
            remembered,
        }
    }

    /// The repo to open on: the one `dir` is inside (its checkout, or a
    /// worktree in it), else the last one it was on, else the first.
    pub fn open_on(&self, repos: &[RepoInfo], dir: &Path) -> Option<String> {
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
        let last = self.remembered.repo.as_deref();
        let last = repos.iter().find(|repo| Some(repo.name.as_str()) == last);
        last.or(repos.first()).map(|repo| repo.name.clone())
    }

    /// The branch of the worker it was last on in `repo`.
    pub fn worker_in(&self, repo: &str) -> Option<&str> {
        self.remembered.workers.get(repo).map(String::as_str)
    }

    /// It is on `repo`, and in it on the worker on `branch`, if any.
    pub fn on(&mut self, repo: &str, branch: Option<&str>) {
        let was = self.remembered.clone();
        self.remembered.repo = Some(repo.to_string());
        if let Some(branch) = branch {
            self.remembered
                .workers
                .insert(repo.to_string(), branch.to_string());
        }
        if self.remembered == was {
            return;
        }
        if let (Some(file), Ok(text)) = (&self.file, serde_json::to_string(&self.remembered)) {
            let _ = fs::write(file, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo(name: &str, path: &Path) -> RepoInfo {
        RepoInfo {
            name: name.to_string(),
            path: path.to_string_lossy().to_string(),
            created_at: String::new(),
            origin: None,
            trouble: None,
            home_of: None,
        }
    }

    #[test]
    fn it_opens_on_the_repo_it_is_run_in_else_the_last_one_and_remembers_each_s_worker() {
        let home = tempfile::tempdir().unwrap();
        let (a, b) = (home.path().join("a"), home.path().join("b"));
        let worktree = b.join(".nit/fix/x");
        fs::create_dir_all(&worktree).unwrap();
        fs::create_dir_all(&a).unwrap();
        let repos = [repo("a", &a), repo("b", &b)];
        let data = home.path();

        let mut memory = Memory::load(data);
        assert_eq!(memory.open_on(&repos, &worktree).as_deref(), Some("b"));
        assert_eq!(memory.open_on(&repos, home.path()).as_deref(), Some("a"));
        memory.on("b", Some("fix/x"));
        memory.on("a", Some("main-work"));
        memory.on("b", None);

        // Read again, as the next run of the TUI would.
        let memory = Memory::load(data);
        assert_eq!(memory.open_on(&repos, home.path()).as_deref(), Some("b"));
        assert_eq!(memory.worker_in("b"), Some("fix/x"));
        assert_eq!(memory.worker_in("a"), Some("main-work"));
        assert_eq!(memory.worker_in("c"), None);
    }
}
