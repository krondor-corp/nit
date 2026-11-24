//! The briefing: what nit tells every worker's agent before its task.
//! Where it is working, what it can call, and how work proceeds.
//!
//! It is a template the account can read and change (`nit config briefing`),
//! kept as a file beside `config.toml`; with no file, the one shipped
//! here is used. It is handed to the harness as an addition to its
//! system prompt, so it holds for the whole session, not just the first
//! message.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

pub const BRIEFING_FILE: &str = "briefing.md";

/// What a worker's agent is told when the account has said nothing else.
pub const DEFAULT: &str = "\
You are a worker started by nit, which runs coding agents in git worktrees.

Where you are
- Repository: {repo}
- Branch: {branch}
- Worktree: {worktree} (your working directory; work only here)
- Linear issue: {issue}

What you can call
- `nit issue show <ID>` prints a Linear issue and the full text of the
  documents it links to. Use it to read your issue again, or another.
- `gh` is the GitHub command line, already signed in.
- The repository's own guide (AGENTS.md or CLAUDE.md) says how to build,
  test and check this project. Read it first.

How to proceed
- Do the task you were given, and only that.
- Commit as you go, in small commits, on this branch. Never commit to or
  push the default branch.
- Run the project's checks before you call the work done.
- When the work is ready, push the branch and open a draft pull request
  with `gh pr create --draft`. Say what changed and why, and name the
  issue if there is one.
- If you are blocked, or the task is unclear, say so plainly and stop.
  A person is watching what you report.
";

/// The names a template may use, as `{name}`.
pub const PLACEHOLDERS: [&str; 4] = ["repo", "branch", "worktree", "issue"];

#[derive(Debug, thiserror::Error)]
pub enum BriefingError {
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("`{{{0}}}` is not something a briefing can say: there is {known}", known = known())]
    UnknownPlaceholder(String),
}

fn known() -> String {
    PLACEHOLDERS
        .iter()
        .map(|name| format!("`{{{name}}}`"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a briefing is filled in with, for one worker.
pub struct Facts<'a> {
    pub repo: &'a str,
    pub branch: &'a str,
    pub worktree: &'a str,
    pub issue: Option<&'a str>,
}

/// The `{names}` in `template`, in order.
fn placeholders(template: &str) -> Vec<&str> {
    let mut found = Vec::new();
    let mut rest = template;
    while let Some(open) = rest.find('{') {
        rest = &rest[open + 1..];
        let Some(close) = rest.find('}') else {
            break;
        };
        let name = &rest[..close];
        // Only a bare word is a placeholder; braces around anything else
        // (code, JSON) are the account's own text.
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            found.push(name);
            rest = &rest[close + 1..];
        }
    }
    found
}

/// Refuse a template that names something nit can't fill in.
pub fn check(template: &str) -> Result<(), BriefingError> {
    match placeholders(template)
        .into_iter()
        .find(|name| !PLACEHOLDERS.contains(name))
    {
        Some(unknown) => Err(BriefingError::UnknownPlaceholder(unknown.to_string())),
        None => Ok(()),
    }
}

/// `template` with its placeholders filled in.
pub fn render(template: &str, facts: &Facts<'_>) -> String {
    template
        .replace("{repo}", facts.repo)
        .replace("{branch}", facts.branch)
        .replace("{worktree}", facts.worktree)
        .replace("{issue}", facts.issue.unwrap_or("none"))
}

/// The account's own briefing, if it has written one.
pub fn read(path: &Path) -> Result<Option<String>, BriefingError> {
    match fs::read_to_string(path) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(source) => Err(BriefingError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

/// The briefing in force: the account's, else the shipped one.
pub fn load(path: &Path) -> Result<String, BriefingError> {
    Ok(read(path)?.unwrap_or_else(|| DEFAULT.to_string()))
}

/// Make `text` the account's briefing, if it reads.
pub fn save(path: &Path, text: &str) -> Result<(), BriefingError> {
    check(text)?;
    let io = |source| BriefingError::Io {
        path: path.to_path_buf(),
        source,
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io)?;
    }
    let partial = path.with_extension("md.nit-partial");
    fs::write(&partial, text).map_err(io)?;
    fs::rename(&partial, path).map_err(io)
}

/// Go back to the shipped briefing. Whether there was one of the
/// account's to remove.
pub fn reset(path: &Path) -> Result<bool, BriefingError> {
    match fs::remove_file(path) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
        Err(source) => Err(BriefingError::Io {
            path: path.to_path_buf(),
            source,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_briefing_reads_and_fills_in() {
        check(DEFAULT).unwrap();
        let text = render(
            DEFAULT,
            &Facts {
                repo: "zim",
                branch: "fix/a",
                worktree: "/code/zim/.nit/fix/a",
                issue: None,
            },
        );
        assert!(text.contains("- Repository: zim"), "{text}");
        assert!(text.contains("- Linear issue: none"), "{text}");
        assert!(placeholders(&text).is_empty(), "{text}");
    }

    #[test]
    fn a_briefing_that_names_something_nit_can_t_fill_in_is_refused() {
        let error = check("You are in {repo}, on {planet}.")
            .unwrap_err()
            .to_string();
        assert!(error.contains("`{planet}`"), "{error}");
        assert!(error.contains("`{worktree}`"), "{error}");
        // Braces that aren't a bare word are the account's own text.
        check("Answer as JSON: {\"ok\": true} or {}.").unwrap();
    }
}
