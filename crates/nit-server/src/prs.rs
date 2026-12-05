//! Watching workers' PRs: finding each worker's, and bringing its agent
//! what it should hear about.
//!
//! [`Watch::look`] is one pass, run by the [`WatchPrs`](crate::tasks::WatchPrs)
//! job each minute. For every worker whose PR is open, or not found yet,
//! it reads the PR from GitHub and records it; then, if the worker hears
//! its PR now (see `PrMode::heard`: always in `ready`, only while a draft
//! in `draft`):
//!
//! - each unresolved review thread is a nit thread (source GitHub) on
//!   its lines in the PR's head, quoted (on its file, its line said, if
//!   the worker's repo hasn't that commit), and
//!   each comment in it not seen yet is a message in it, from its author's
//!   login: new ones go to the agent as any thread does;
//! - a failing check, or the PR conflicting with its base, is said in the
//!   worker's task thread, once per head commit (`pr_reports`).
//!
//! The agent's answers in a GitHub thread are posted back from the
//! [`outbox`](crate::outbox).
//!
//! A merged PR ends its worker: the session is ended, the worktree
//! removed (whatever is uncommitted in it: the work has landed) and the
//! local branch deleted. Its threads stay, and their snapshots until
//! `nit repo prune`.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;

use tokio::task::spawn_blocking;

use nit_api::threads::{Author, Source};
use nit_core::checkout::{Checkout, Snapshot};
use nit_core::names::CommitId;

use crate::github::queries::pr_for_branch::PrForBranch;
use crate::github::queries::pr_status::{Pr as GitHubPr, PrStatus, ReviewThread};
use crate::github::{Client, GitHubError, Remote, MARKER};
use crate::state::AppState;
use crate::tasks::DeliverThreads;
use crate::threads::{Anchor, Message, NewThread, Said, Thread};
use crate::worktrees::{Pr, Worktree};

/// How much of a failed job's log a failing check is said with.
const LOG_TAIL: usize = 40;

/// What a pass did, for the log and for tests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Watched {
    /// Workers whose PR was found this pass.
    pub found: usize,
    /// Review threads new to nit.
    pub threads: usize,
    /// Comments new to nit, in threads it had.
    pub comments: usize,
    /// Failing checks and conflicts said in task threads.
    pub reports: usize,
    /// Workers ended because their PR merged.
    pub merged: usize,
    /// What went wrong, as `repo/branch: why`.
    pub failed: Vec<String>,
}

pub struct Watch;

impl Watch {
    /// One pass over every watched worker. Changes nothing on GitHub.
    pub async fn look(state: &AppState) -> Result<Watched, GitHubError> {
        let workers = Worktree::ls_watched(&state.db)
            .await
            .map_err(|e| GitHubError::Http(e.to_string()))?;
        Self::look_at(workers, state).await
    }

    /// `worker` alone, now: what a person asks for rather than waiting
    /// for the next pass.
    pub async fn look_one(worker: Worktree, state: &AppState) -> Result<Watched, GitHubError> {
        Self::look_at(vec![worker], state).await
    }

    async fn look_at(workers: Vec<Worktree>, state: &AppState) -> Result<Watched, GitHubError> {
        let mut watched = Watched::default();
        if workers.is_empty() {
            return Ok(watched);
        }
        let github = Client::new(
            &state.environment.github_url,
            state.environment.github_token.as_deref(),
        )
        .await?;
        let mut remotes: HashMap<PathBuf, Result<Remote, String>> = HashMap::new();
        for mut worker in workers {
            let root = worker.repo_path().to_path_buf();
            if !remotes.contains_key(&root) {
                let of = root.clone();
                let remote = spawn_blocking(move || Remote::of(&of))
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|r| r.map_err(|e| e.to_string()));
                remotes.insert(root.clone(), remote);
            }
            let remote = match &remotes[&root] {
                Ok(remote) => remote.clone(),
                // A repo not on GitHub has no PRs to watch.
                Err(_) => continue,
            };
            if let Err(e) = Self::worker(&mut worker, &remote, &github, state, &mut watched).await {
                watched.failed.push(format!("{}: {e}", worker.label()));
            }
        }
        Ok(watched)
    }

    async fn worker(
        worker: &mut Worktree,
        remote: &Remote,
        github: &Client,
        state: &AppState,
        watched: &mut Watched,
    ) -> Result<(), String> {
        let db = &state.db;
        let said = |e: &dyn fmt::Display| e.to_string();
        let number = match worker.pr() {
            Some(pr) => pr.number,
            None => {
                let found = github
                    .execute(PrForBranch {
                        owner: &remote.owner,
                        name: &remote.name,
                        branch: worker.branch().as_str(),
                    })
                    .await
                    .map_err(|e| said(&e))?;
                let Some(found) = found else {
                    return Ok(());
                };
                watched.found += 1;
                found.number
            }
        };
        let pr = github
            .execute(PrStatus {
                owner: &remote.owner,
                name: &remote.name,
                number,
            })
            .await
            .map_err(|e| said(&e))?;
        let recorded = Pr {
            number: pr.number,
            url: pr.url.clone(),
            draft: pr.is_draft,
            state: pr.state.as_str().to_string(),
        };
        worker.set_pr(&recorded, db).await.map_err(|e| said(&e))?;
        if recorded.state == "merged" {
            let (root, branch) = (worker.repo_path().to_path_buf(), worker.branch().clone());
            worker
                .clone()
                .remove(true, state)
                .await
                .map_err(|e| format!("PR #{} merged, but its worker stays: {e}", pr.number))?;
            spawn_blocking(move || Checkout::discover(&root)?.delete_branch(&branch))
                .await
                .map_err(|e| said(&e))?
                .map_err(|e| format!("PR #{} merged, but its branch stays: {e}", pr.number))?;
            watched.merged += 1;
            return Ok(());
        }
        if recorded.state != "open" || !worker.pr_mode().heard(pr.is_draft) {
            return Ok(());
        }
        let mut news = false;
        for thread in pr.threads.iter().filter(|t| !t.resolved) {
            news |= Self::review_thread(worker, thread, &pr.head, state, watched).await?;
        }
        news |= Self::reports(worker, &pr, remote, github, state, watched).await?;
        if news {
            let deliver = DeliverThreads {
                worktree: worker.id(),
            };
            state.tasks.push(deliver).await.map_err(|e| said(&e))?;
        }
        Ok(())
    }

    /// A review thread: started in nit if it is new, else what was said
    /// in it since. Whether there was anything new.
    async fn review_thread(
        worker: &Worktree,
        review: &ReviewThread,
        head: &str,
        state: &AppState,
        watched: &mut Watched,
    ) -> Result<bool, String> {
        let db = &state.db;
        let said = |e: &dyn fmt::Display| e.to_string();
        let mut fresh = Vec::new();
        for comment in &review.comments {
            // nit's own posts for the agent are never someone's comment.
            if comment.body.contains(MARKER) {
                continue;
            }
            if !Message::has_external(&comment.id, db)
                .await
                .map_err(|e| said(&e))?
            {
                fresh.push(comment);
            }
        }
        let existing = Thread::by_external(Source::Github, &review.id, db)
            .await
            .map_err(|e| said(&e))?;
        let (mut thread, rest) = match existing {
            Some(thread) => (thread, &fresh[..]),
            None => {
                let Some((first, rest)) = fresh.split_first() else {
                    return Ok(false);
                };
                let anchor = Self::anchor(worker, review, head).await;
                let body = match (&anchor, review.line) {
                    // Its lines it could not be anchored to are said.
                    (Anchor::File { .. }, Some(line)) => format!("(line {line}) {}", first.body),
                    _ => first.body.clone(),
                };
                let snapshot = match &anchor {
                    Anchor::Lines { snapshot, .. } => Some(snapshot.clone()),
                    _ => None,
                };
                let new = NewThread {
                    snapshot: snapshot.as_ref(),
                    source: Source::Github,
                    external_id: Some(&review.id),
                    author_name: Some(&first.author),
                    message_id: Some(&first.id),
                    ..NewThread::in_nit(worker, anchor, Author::Github, &body)
                };
                let thread = Thread::create(&new, db).await.map_err(|e| said(&e))?;
                watched.threads += 1;
                (thread, rest)
            }
        };
        for comment in rest {
            let said_there = Said {
                author_name: Some(&comment.author),
                external_id: Some(&comment.id),
                ..Said::just(Author::Github, &comment.body)
            };
            thread
                .follow_up(&said_there, db)
                .await
                .map_err(|e| said(&e))?;
            watched.comments += 1;
        }
        Ok(!fresh.is_empty())
    }

    /// What a review thread is on: its lines in the PR's head, quoted,
    /// when the worker's repo has that commit; else its file, or the
    /// worker.
    async fn anchor(worker: &Worktree, review: &ReviewThread, head: &str) -> Anchor {
        let Some(path) = review.path.clone() else {
            return Anchor::Worker;
        };
        let file = Anchor::File { path: path.clone() };
        let (Some(end), Some(dir)) = (review.line, worker.path().map(PathBuf::from)) else {
            return file;
        };
        let start = review.start_line.unwrap_or(end).min(end);
        let Ok(commit) = CommitId::parse(head) else {
            return file;
        };
        let (of, at) = (commit.clone(), path.clone());
        let quote = spawn_blocking(move || Snapshot::of(of).lines(&dir, &at, start, end)).await;
        match quote {
            Ok(Ok(Some(quote))) => Anchor::Lines {
                path,
                start,
                end,
                snapshot: commit,
                quote,
            },
            _ => file,
        }
    }

    /// Failing checks and a conflict, said in the task thread once per
    /// head commit. Whether anything was said.
    async fn reports(
        worker: &Worktree,
        pr: &GitHubPr,
        remote: &Remote,
        github: &Client,
        state: &AppState,
        watched: &mut Watched,
    ) -> Result<bool, String> {
        let db = &state.db;
        let said = |e: &dyn fmt::Display| e.to_string();
        let head: String = pr.head.chars().take(7).collect();
        let mut lines = Vec::new();
        for check in pr.checks.iter().filter(|c| c.failed) {
            let what = format!("check:{}@{}", check.name, pr.head);
            if !worker.first_report(&what, db).await.map_err(|e| said(&e))? {
                continue;
            }
            let mut text = format!("nit: CI failed on {head}: {}", check.name);
            if let Some(url) = &check.url {
                text.push_str(&format!("\n{url}"));
            }
            if let Some(job) = check.job {
                match github.job_log_tail(remote, job, LOG_TAIL).await {
                    Ok(tail) if !tail.is_empty() => text.push_str(&format!("\n```\n{tail}\n```")),
                    Ok(_) => {}
                    Err(e) => tracing::warn!("{}: no log for {}: {e}", worker.label(), check.name),
                }
            }
            lines.push(text);
        }
        if pr.conflicts {
            let what = format!("conflict@{}", pr.head);
            if worker.first_report(&what, db).await.map_err(|e| said(&e))? {
                lines.push(format!(
                    "nit: the PR conflicts with its base at {head}: merge or rebase it, and push."
                ));
            }
        }
        if lines.is_empty() {
            return Ok(false);
        }
        watched.reports += lines.len();
        let body = lines.join("\n\n");
        let in_task = Said::just(Author::Nit, &body);
        match Thread::task_of(worker.id(), db)
            .await
            .map_err(|e| said(&e))?
        {
            Some(mut task) => task.follow_up(&in_task, db).await.map_err(|e| said(&e))?,
            // A worker started with nothing to do has no task thread: it
            // is told on the worker.
            None => {
                let new = NewThread::in_nit(worker, Anchor::Worker, Author::Nit, &body);
                Thread::create(&new, db).await.map_err(|e| said(&e))?;
            }
        }
        Ok(true)
    }
}
