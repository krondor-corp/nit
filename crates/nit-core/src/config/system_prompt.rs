//! [`SystemPrompt`] — what nit tells every worker's agent before its
//! task: where it is working, what it can call, and how work proceeds.
//!
//! It is a template the user can read and change (`nit config
//! prompt`), kept as a file beside `config.toml`; with no file, the one
//! shipped here is used. It is handed to the harness as an addition to
//! its system prompt, so it holds for the whole session, not just the
//! first message.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use crate::names::{Branch, IssueId, RepoName};

/// What a worker's agent is told when the user has said nothing else.
const SHIPPED: &str = "\
You are a worker started by nit, which runs coding agents in git worktrees.

Where you are
- Repository: {repo}
- Branch: {branch}
- Worktree: {worktree} (your working directory; work only here)
- Linear issue: {issue}

What you can call
- `nit issue show` prints your Linear issue and the full text of the
  documents it links to. `nit issue show <ID>` prints another.
- Work you find that is outside your task: file it as a Linear issue
  with nit's `issue_new` tool rather than doing it. Name one of the
  repo's pickup rules (`repo_issues` lists them) and that rule's agent
  starts on it; leave the rule out to leave it for a person.
- `gh` is the GitHub command line, already signed in.
- The repository's own guide (AGENTS.md or CLAUDE.md) says how to build,
  test and check this project. Read it first.

How to proceed
- Do the task you were given, and only that.
- Commit as you go, in small commits, on this branch. Never commit to or
  push the default branch.
- Run the project's checks before you call the work done.
- When the work is ready, push the branch and open its pull request the
  way nit tells you with your task (ready for review, or a draft). Say
  what changed and why, and name the issue if there is one.
- If you are blocked, or the task is unclear, say so plainly and stop.
  A person is watching what you report.

Feedback
- Your task is a thread too: nit gives you its id with it. Answer it
  when you stop, as any thread: what you did, or a question. More said
  about the task comes to you in that thread.
- Feedback comes to you as threads: a person's comment on your work (on
  the whole of it, a file, or some lines), or a review of several.
  nit tells you their ids; read each with nit's `thread_get` tool.
  `thread_ls` lists every thread of yours, if you need to find one.
- Answer every thread you are given before you stop, with nit's tools:
  `thread_say` to answer or ask back; `thread_close` as `resolved` when
  you have dealt with it (say what you did in `reason`, and name the
  `commit`) or as `ignored` when you will not act on it (say why). When
  a person has to decide, ask with `thread_say`. nit will not let you
  stop with one unanswered.
";

/// The names a template may use, as `{name}`.
const PLACEHOLDERS: [&str; 4] = ["repo", "branch", "worktree", "issue"];

#[derive(Debug, thiserror::Error)]
pub enum SystemPromptError {
    #[error("{}: {error}", path.display())]
    Io { path: PathBuf, error: io::Error },
    #[error("`{{{0}}}` is not something a system prompt can say: there is {known}", known = SystemPrompt::placeholders())]
    UnknownPlaceholder(String),
}

/// What a system prompt is filled in with, for one worker.
pub struct Facts<'a> {
    pub repo: &'a RepoName,
    pub branch: &'a Branch,
    pub worktree: &'a Path,
    pub issue: Option<&'a IssueId>,
}

/// The template in force.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemPrompt {
    text: String,
    shipped: bool,
}

impl SystemPrompt {
    /// The one in force: the user's at `path`, else the shipped one.
    pub fn load(path: &Path) -> Result<Self, SystemPromptError> {
        match fs::read_to_string(path) {
            Ok(text) => Ok(Self {
                text,
                shipped: false,
            }),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(Self {
                text: SHIPPED.to_string(),
                shipped: true,
            }),
            Err(error) => Err(SystemPromptError::Io {
                path: path.to_path_buf(),
                error,
            }),
        }
    }

    /// Make `text` the user's own, at `path`, if nit can fill it in.
    pub fn save(path: &Path, text: &str) -> Result<Self, SystemPromptError> {
        Self::check(text)?;
        let io = |error| SystemPromptError::Io {
            path: path.to_path_buf(),
            error,
        };
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        let partial = path.with_extension("md.nit-partial");
        fs::write(&partial, text).map_err(io)?;
        fs::rename(&partial, path).map_err(io)?;
        Self::load(path)
    }

    /// Discard the user's own at `path`: back to the shipped one.
    pub fn reset(path: &Path) -> Result<Self, SystemPromptError> {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(SystemPromptError::Io {
                    path: path.to_path_buf(),
                    error,
                })
            }
        }
        Self::load(path)
    }

    /// The template, placeholders and all.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Whether this is the one nit ships, not one the user wrote.
    pub fn is_shipped(&self) -> bool {
        self.shipped
    }

    /// The template with its placeholders filled in for one worker.
    pub fn render(&self, facts: &Facts<'_>) -> String {
        let issue = facts.issue.map(IssueId::to_string);
        self.text
            .replace("{repo}", facts.repo.as_str())
            .replace("{branch}", facts.branch.as_str())
            .replace("{worktree}", &facts.worktree.to_string_lossy())
            .replace("{issue}", issue.as_deref().unwrap_or("none"))
    }

    /// Refuse a template that names something nit can't fill in.
    fn check(text: &str) -> Result<(), SystemPromptError> {
        match Self::named_in(text)
            .into_iter()
            .find(|name| !PLACEHOLDERS.contains(name))
        {
            Some(unknown) => Err(SystemPromptError::UnknownPlaceholder(unknown.to_string())),
            None => Ok(()),
        }
    }

    /// The `{names}` in `text`, in order. Only a bare word is one; braces
    /// around anything else (code, JSON) are the user's own text.
    fn named_in(text: &str) -> Vec<&str> {
        let mut found = Vec::new();
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            rest = &rest[open + 1..];
            let Some(close) = rest.find('}') else {
                break;
            };
            let name = &rest[..close];
            if !name.is_empty() && name.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                found.push(name);
                rest = &rest[close + 1..];
            }
        }
        found
    }

    /// The placeholders there are, as a sentence would list them.
    fn placeholders() -> String {
        PLACEHOLDERS
            .iter()
            .map(|name| format!("`{{{name}}}`"))
            .collect::<Vec<_>>()
            .join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shipped_prompt_reads_and_fills_in() {
        SystemPrompt::check(SHIPPED).unwrap();
        let prompt = SystemPrompt::load(Path::new("/no/such/prompt.md")).unwrap();
        assert!(prompt.is_shipped());
        let text = prompt.render(&Facts {
            repo: &RepoName::parse("zim").unwrap(),
            branch: &Branch::parse("fix/a").unwrap(),
            worktree: Path::new("/code/zim/.nit/fix/a"),
            issue: None,
        });
        assert!(text.contains("- Repository: zim"), "{text}");
        assert!(text.contains("- Linear issue: none"), "{text}");
        assert!(SystemPrompt::named_in(&text).is_empty(), "{text}");
    }

    #[test]
    fn a_prompt_that_names_something_nit_can_t_fill_in_is_refused() {
        let error = SystemPrompt::check("You are in {repo}, on {planet}.")
            .unwrap_err()
            .to_string();
        assert!(error.contains("`{planet}`"), "{error}");
        assert!(error.contains("`{worktree}`"), "{error}");
        // Braces that aren't a bare word are the user's own text.
        SystemPrompt::check("Answer as JSON: {\"ok\": true} or {}.").unwrap();
    }
}
