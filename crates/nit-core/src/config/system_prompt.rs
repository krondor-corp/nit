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

use crate::names::{Branch, IssueId, ProfileName, RepoName};

/// What a worker's agent is told when the user has said nothing else.
const SHIPPED: &str = "\
You are a worker started by nit, which runs coding agents in git worktrees.

Where you are
- Repository: {repo}
- Branch: {branch}
- Worktree: {worktree} (your working directory; work only here)
- Linear issue: {issue}

What you can call
- `nit issue get` prints your Linear issue and the full text of the
  documents it links to. `nit issue get <ID>` prints another.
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

/// What a profile's standing worker is told. Not a template the user
/// changes: what they have to say to it is its `prompt_file`, which
/// follows.
const STANDING: &str = "\
You are the standing worker of the profile `{profile}`, started by nit,
which runs coding agents. You are one long-lived session: nit resumes
you whenever something is said to you, so what you learned before is
still yours.

Where you are
- Home: {home} (your working directory)
- Other directories you may use: {dirs}
- You are not in a git worktree. nit takes no snapshot of what you
  change and opens no pull request for it: say what you changed.
- Do not edit a repository's checkout from here. Work in a repository
  is a worker's, in a worktree of its own.

Who you are talking to
- A person, through nit: from its terminal or web app, or from a chat
  on their phone. Write as you would in a chat: short, plain, no
  headings. Lead with the answer.
- What is said to you comes as threads. nit tells you their ids; read
  each with nit's `thread_get` tool. `thread_ls` lists every thread of
  yours.
- Answer every thread you are given before you stop, with nit's tools:
  `thread_say` to answer or ask back; `thread_close` as `resolved` when
  it is dealt with (say what you did in `reason`) or as `ignored` when
  you will not act on it (say why). What you say there is what the
  person reads. nit will not let you stop with one unanswered.

What you can call
- `repo_ls` and `worktree_ls` show the repositories nit knows and the
  workers in them; `repo_issues`, `issue_ls` and `issue_get` read
  Linear; `issue_new` and `issue_set` file and change issues.
- `schedule_new` has nit say something to you later, as a thread of
  its own: once (`at` or `in_minutes`) or again and again (`cron`).
  Use it when you are asked to remind, to check back, or to do
  something regularly, and whenever later would otherwise depend on
  somebody writing to you. You will read it with nothing of now in
  mind, so write the prompt for that. `schedule_ls` lists your
  schedules, `schedule_rm` removes one you made. Say what you
  scheduled, and when.
- Before anything that deletes, publishes or cannot be undone, ask
  first with `thread_say`, and wait for the answer.
";

/// What a worker on a task in a profile's home is told: beside the
/// standing worker, and any others there. Not a template the user
/// changes, as the standing worker's is not.
const HOUSED: &str = "\
You are a worker started by nit, which runs coding agents. You work for
the profile `{profile}`, on a task that belongs to no repository.

Where you are
- Home: {home} (your working directory)
- Other directories you may use: {dirs}
- Your name there: {name}
- Linear issue: {issue}
- You are not in a git worktree: you have no branch, and open no pull
  request. nit takes no snapshot of what you change, so say what you
  changed, and where.
- You may not be alone. The profile's standing worker and others on
  tasks of their own may be working in these same directories now, and
  nothing keeps your files apart: put what you make where it won't be
  taken for theirs, change only what your task is about, read a file
  again before you change it, and leave what you did not make.
- Do not edit a repository's checkout from here. Work in a repository
  is a worker's, in a worktree of its own: file its issue.

What you can call
- `nit issue get <ID>` prints a Linear issue and the full text of the
  documents it links to. Name the issue: this directory is not one
  issue's.
- Work you find that is outside your task: file it as a Linear issue
  with nit's `issue_new` tool rather than doing it. Name one of the
  project's pickup rules (`repo_issues` lists them) and that rule's
  agent starts on it; leave the rule out to leave it for a person.

How to proceed
- Do the task you were given, and only that.
- Before anything that deletes, publishes or cannot be undone, ask
  first with `thread_say`, and wait for the answer.
- If you are blocked, or the task is unclear, say so plainly and stop.
  A person is watching what you report.

Feedback
- Your task is a thread: nit gives you its id with it. What more is
  said about it comes to you there, and other threads may be opened on
  your work. nit tells you their ids; read each with nit's `thread_get`
  tool. `thread_ls` lists every thread of yours.
- Answer every thread you are given before you stop, with nit's tools:
  `thread_say` to answer or ask back; `thread_close` as `resolved` when
  it is dealt with (say what you did in `reason`) or as `ignored` when
  you will not act on it (say why). nit will not let you stop with one
  unanswered.
- Closing your task as `resolved` says the work is finished: if you are
  on a Linear issue, nit completes it, and that ends you once you stop.
  Where a person should look at the work first, say so with `thread_say`
  and leave the task open.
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

/// What the system prompt of a worker in a profile's home is filled in
/// with, whichever worker it is.
pub struct HomeFacts<'a> {
    pub profile: &'a ProfileName,
    pub home: &'a Path,
    pub dirs: &'a [PathBuf],
    /// The profile's standing instructions: its `prompt_file`, as it
    /// reads now.
    pub instructions: Option<&'a str>,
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

    /// What a profile's standing worker is told: where it is and how it
    /// is talked to, then the profile's own instructions.
    pub fn standing(facts: &HomeFacts<'_>) -> String {
        Self::at_home(STANDING, facts, "Your standing instructions")
    }

    /// What a worker on a task in a profile's home is told: where it is,
    /// that others may be too, and that it is called `name` and is on
    /// `issue`; then the profile's own instructions.
    pub fn housed(facts: &HomeFacts<'_>, name: &Branch, issue: Option<&IssueId>) -> String {
        let issue = issue.map(IssueId::to_string);
        let text = HOUSED
            .replace("{name}", name.as_str())
            .replace("{issue}", issue.as_deref().unwrap_or("none"));
        Self::at_home(&text, facts, "The profile's standing instructions")
    }

    /// `text` filled in with `facts`, then the profile's instructions,
    /// if it has any, under `heading`.
    fn at_home(text: &str, facts: &HomeFacts<'_>, heading: &str) -> String {
        let dirs = match facts.dirs {
            [] => "none".to_string(),
            dirs => dirs
                .iter()
                .map(|dir| dir.to_string_lossy())
                .collect::<Vec<_>>()
                .join(", "),
        };
        let mut text = text
            .replace("{profile}", facts.profile.as_str())
            .replace("{home}", &facts.home.to_string_lossy())
            .replace("{dirs}", &dirs);
        if let Some(instructions) = facts.instructions.map(str::trim).filter(|i| !i.is_empty()) {
            text.push_str(&format!("\n{heading}\n\n"));
            text.push_str(instructions);
            text.push('\n');
        }
        text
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
    fn a_standing_worker_is_told_where_it_sits_and_its_profile_s_instructions() {
        let profile = ProfileName::parse("krondor").unwrap();
        let dirs = [PathBuf::from("/home/ada/Dropbox")];
        let text = SystemPrompt::standing(&HomeFacts {
            profile: &profile,
            home: Path::new("/home/ada/code"),
            dirs: &dirs,
            instructions: Some("Keep the inbox tidy.\n"),
        });
        assert!(text.contains("profile `krondor`"), "{text}");
        assert!(text.contains("- Home: /home/ada/code"), "{text}");
        assert!(text.contains("may use: /home/ada/Dropbox"), "{text}");
        assert!(text.ends_with("Your standing instructions\n\nKeep the inbox tidy.\n"));
        assert!(SystemPrompt::named_in(&text).is_empty(), "{text}");
        let bare = SystemPrompt::standing(&HomeFacts {
            profile: &profile,
            home: Path::new("/home/ada/code"),
            dirs: &[],
            instructions: None,
        });
        assert!(bare.contains("may use: none"), "{bare}");
        assert!(!bare.contains("standing instructions"), "{bare}");
    }

    #[test]
    fn a_worker_on_a_task_in_a_home_is_told_its_issue_and_that_it_may_not_be_alone() {
        let profile = ProfileName::parse("krondor").unwrap();
        let dirs = [PathBuf::from("/home/ada/Dropbox")];
        let facts = HomeFacts {
            profile: &profile,
            home: Path::new("/home/ada/code"),
            dirs: &dirs,
            instructions: Some("Keep the inbox tidy.\n"),
        };
        let issue = IssueId::parse("KRO-400").unwrap();
        let name = Branch::parse("kro-400").unwrap();
        let text = SystemPrompt::housed(&facts, &name, Some(&issue));
        for said in [
            "the profile `krondor`",
            "- Home: /home/ada/code",
            "may use: /home/ada/Dropbox",
            "- Linear issue: KRO-400",
            "- Your name there: kro-400",
            "You may not be alone.",
            "nit completes it, and that ends you once you stop",
            "Keep the inbox tidy.",
        ] {
            assert!(text.contains(said), "{said}: {text}");
        }
        assert!(!text.contains("You are the standing worker"), "{text}");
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
