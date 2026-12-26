//! Watching workers' issues: ending a worker whose Linear issue is
//! closed, and telling its agent what people change and say on it.
//!
//! [`Watch::look`] is one pass, run by the
//! [`WatchIssues`](crate::tasks::WatchIssues) job each minute. It asks each
//! profile's Linear once how the issues its workers are on are now, and
//! acts on those closed since it last looked (`Worktree::issue_state`):
//! one that was closed when its worker started is not.
//!
//! - **Completed** ends the worker once its agent is out of its turn and
//!   owes no thread an answer, so one that closes its own issue still
//!   says what it did.
//! - **Canceled** (or a duplicate) ends it now.
//!
//! A worker in a home is ended whatever is in the home, which stays. A
//! repo's worker is not ended with uncommitted work in its worktree: that
//! is said, once, in its task thread, and the worker left. Nor is one with
//! an open PR, which is [`prs`](crate::prs)' to end: Linear's GitHub
//! integration completes an issue as its PR merges, and only the merge
//! deletes the local branch.
//!
//! A worker that stays hears its issue, in its task thread, as its agent
//! hears its PR: each comment a person has written since, as theirs, and
//! a new title or description, with its text. What its agent was last told
//! is kept ([`IssueTold`]), first as the spawn's brief said it. Comments by
//! bots and integrations, and the agent's own changes to its issue, are
//! not news.
//!
//! Missing is not closed: an issue Linear doesn't return, and Linear not
//! answering, change nothing.

use std::collections::HashMap;
use std::fmt;

use tokio::task::spawn_blocking;

use nit_api::linear::IssueState;
use nit_api::threads::Author;
use nit_api::worktrees::{Activity, WorktreeState};
use nit_core::checkout::Checkout;
use nit_core::config::{Config, ConfigError, Profile};
use nit_core::names::{IssueId, ProfileName};

use crate::github::Remote;
use crate::linear::{Asked, News};
use crate::prs;
use crate::state::AppState;
use crate::tasks::DeliverThreads;
use crate::threads::{Message, Said, Thread};
use crate::worktrees::{IssueTold, Pr, RemoveError, Worktree};

/// What a pass did, for the log and for tests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Watched {
    /// Workers ended because their issue closed.
    pub ended: usize,
    /// Workers on a completed issue whose agents are not done talking.
    pub waiting: usize,
    /// Workers left though their issue closed, which was said.
    pub left: usize,
    /// Comments on issues said in task threads.
    pub comments: usize,
    /// Issues whose new title or description was said.
    pub edits: usize,
    /// What went wrong, as `repo branch: why`, or `profile: why`.
    pub failed: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum WatchError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// How each issue asked about is, by the profile that was asked: `None`
/// for one whose Linear did not answer.
type Answers = HashMap<ProfileName, Option<HashMap<IssueId, News>>>;

pub struct Watch;

impl Watch {
    /// One pass over every worker on an issue. Changes nothing in Linear.
    pub async fn look(state: &AppState) -> Result<Watched, WatchError> {
        let mut watched = Watched::default();
        let workers = Worktree::ls_on_issues(&state.db).await?;
        if workers.is_empty() {
            return Ok(watched);
        }
        let config = state.config().await?;
        let answers = Self::ask(&workers, &config, state, &mut watched).await;
        for worker in workers {
            let Some(now) = Self::news_of(&worker, &config, &answers) else {
                continue;
            };
            let label = worker.label();
            let heard = async {
                if Self::worker(&worker, now.state, state, &mut watched).await? {
                    Self::hear(&worker, now, state, &mut watched).await?;
                }
                Ok::<_, String>(())
            };
            if let Err(e) = heard.await {
                watched.failed.push(format!("{label}: {e}"));
            }
        }
        Ok(watched)
    }

    /// Ask each profile, once, about every issue that may be its own.
    async fn ask(
        workers: &[Worktree],
        config: &Config,
        state: &AppState,
        watched: &mut Watched,
    ) -> Answers {
        let mut asked: Vec<(&Profile, Vec<Asked>)> = Vec::new();
        for worker in workers {
            let Some(issue) = worker.issue() else {
                continue;
            };
            let heard_to = worker.issue_told().and_then(|told| told.comments_to);
            let ask = (issue.clone(), heard_to);
            for profile in config.profiles_for(worker.repo(), issue.team()) {
                match asked.iter_mut().find(|(p, _)| *p == profile) {
                    Some((_, issues)) => issues.push(ask.clone()),
                    None => asked.push((profile, vec![ask.clone()])),
                }
            }
        }
        let mut answers = Answers::new();
        for (profile, issues) in asked {
            let answer = match state.linear(profile).await {
                Ok(linear) => linear.news_of(&issues).await.map_err(|e| e.to_string()),
                Err(e) => Err(e.to_string()),
            };
            if let Err(e) = &answer {
                watched.failed.push(format!("{profile}: {e}"));
            }
            answers.insert(profile.name().clone(), answer.ok());
        }
        answers
    }

    /// How `worker`'s issue is now, if that is known: every profile it
    /// may be in answered, and one of them has it.
    fn news_of<'a>(worker: &Worktree, config: &Config, answers: &'a Answers) -> Option<&'a News> {
        let issue = worker.issue()?;
        let mut found = Vec::new();
        for profile in config.profiles_for(worker.repo(), issue.team()) {
            let answer = answers.get(profile.name())?.as_ref()?;
            found.extend(answer.get(issue));
        }
        match found.as_slice() {
            [one] => Some(one),
            _ => None,
        }
    }

    /// `worker`'s issue is `now`: act on it, if it has just been closed.
    /// Whether the worker is still there.
    async fn worker(
        worker: &Worktree,
        now: IssueState,
        state: &AppState,
        watched: &mut Watched,
    ) -> Result<bool, String> {
        let db = &state.db;
        let said = |e: &dyn fmt::Display| e.to_string();
        // As it is now: Linear took a moment to answer, in which it may
        // have ended, or been started again on an issue known to be closed.
        let Some(mut worker) = Worktree::find_by_id(worker.id(), db)
            .await
            .map_err(|e| said(&e))?
        else {
            return Ok(false);
        };
        let was = worker.issue_state();
        if was == Some(now) {
            return Ok(true);
        }
        // Open, or moved from one way of being closed to another; or never
        // looked at before, so not known to have changed.
        if !now.is_done() || was.is_none_or(IssueState::is_done) {
            worker.saw_issue(now, db).await.map_err(|e| said(&e))?;
            return Ok(true);
        }
        worker.observe(state).await;
        // Being set up, or taken down: looked at again when it is not.
        if worker.state() == WorktreeState::Starting {
            watched.waiting += 1;
            return Ok(true);
        }
        if now == IssueState::Completed && !Self::finished(&worker, state).await? {
            watched.waiting += 1;
            return Ok(true);
        }
        if worker.home_of().is_none() {
            let Some(looked) = Self::with_pr(worker, state).await? else {
                return Ok(false); // It had merged, and that ended it.
            };
            worker = looked;
            if let Some(pr) = Self::open_pr(&worker) {
                // Completed, it is left to the merge, and is looked at again
                // should the PR be closed instead.
                if now != IssueState::Completed {
                    let why = format!("its PR #{} is open", pr.number);
                    Self::leave(worker, now, &why, state, watched).await?;
                    return Ok(true);
                }
                return Ok(true);
            }
            if Self::has_changes(&worker).await? {
                let why = "its worktree has uncommitted work";
                Self::leave(worker, now, why, state, watched).await?;
                return Ok(true);
            }
        }
        match worker.clone().remove(false, state).await {
            Ok(()) => {
                tracing::info!("{}: ended, its issue is {now}", worker.label());
                watched.ended += 1;
                Ok(false)
            }
            // Changed since it was looked at, or git won't for a reason of
            // its own: it would be refused again.
            Err(RemoveError::Checkout(e)) => {
                let why = format!("its worktree could not be removed ({e})");
                Self::leave(worker, now, &why, state, watched).await?;
                Ok(true)
            }
            Err(e) => Err(format!("its issue is {now}, but it stays: {e}")),
        }
    }

    /// What is new on `worker`'s issue, as it is `now`, said in its task
    /// thread for its agent.
    async fn hear(
        worker: &Worktree,
        now: &News,
        state: &AppState,
        watched: &mut Watched,
    ) -> Result<(), String> {
        let db = &state.db;
        let said = |e: &dyn fmt::Display| e.to_string();
        let asked_with = worker.issue_told();
        let Some(mut worker) = Worktree::find_by_id(worker.id(), db)
            .await
            .map_err(|e| said(&e))?
        else {
            return Ok(());
        };
        // Told more since Linear was asked (started again, or its agent
        // changed the issue): the answer may be older than what it knows.
        // Being started, it is about to be. Either is for the next look.
        if worker.state() == WorktreeState::Starting || worker.issue_told() != asked_with {
            return Ok(());
        }
        let mut told = IssueTold::of(&now.title, now.description.as_deref(), &now.comments);
        let Some(before) = asked_with else {
            // What it knows was never kept: it is taken to know this.
            return worker.told_issue(&told, db).await.map_err(|e| said(&e));
        };
        told.comments_to = told.comments_to.max(before.comments_to);
        if told == before {
            return Ok(());
        }
        let issue = worker.issue().map(IssueId::to_string).unwrap_or_default();
        let mut news = false;
        if let Some(edit) = Self::edit(&issue, now, &told, &before) {
            Thread::say_in_task(&worker, &Said::just(Author::Nit, &edit), db)
                .await
                .map_err(|e| said(&e))?;
            watched.edits += 1;
            news = true;
        }
        for comment in &now.comments {
            let Some(by) = &comment.by else {
                continue;
            };
            if before.comments_to.is_some_and(|to| comment.at <= to) {
                continue;
            }
            news = true;
            // Said by a look that got no further.
            if Message::has_external(&comment.id, db)
                .await
                .map_err(|e| said(&e))?
            {
                continue;
            }
            let body = comment.text();
            let theirs = Said {
                author_name: Some(by),
                external_id: Some(&comment.id),
                ..Said::just(Author::Linear, &body)
            };
            Thread::say_in_task(&worker, &theirs, db)
                .await
                .map_err(|e| said(&e))?;
            watched.comments += 1;
        }
        if news {
            let deliver = DeliverThreads {
                worktree: worker.id(),
            };
            state.tasks.push(deliver).await.map_err(|e| said(&e))?;
        }
        // Last, so that what could not be said is said by the next look.
        worker.told_issue(&told, db).await.map_err(|e| said(&e))
    }

    /// What `issue`'s agent is told of a new title or description; `None`
    /// if both are as it was told `before`.
    fn edit(issue: &str, now: &News, told: &IssueTold, before: &IssueTold) -> Option<String> {
        let mut parts = Vec::new();
        if told.title != before.title {
            parts.push(format!("Its title is now: {}", now.title.trim()));
        }
        if told.description != before.description {
            parts.push(match &now.description {
                Some(text) => format!("Its description is now:\n\n{}", text.trim()),
                None => "Its description is now empty.".to_string(),
            });
        }
        if parts.is_empty() {
            return None;
        }
        Some(format!(
            "nit: {issue} was changed in Linear. {}\n\n`nit issue get {issue}` prints it with the \
             documents it links to.",
            parts.join("\n\n")
        ))
    }

    /// Whether `worker`'s agent is out of its turn, with nothing to answer
    /// or on its way to it. One whose session has ended has no more to
    /// say.
    async fn finished(worker: &Worktree, state: &AppState) -> Result<bool, String> {
        if worker.state() != WorktreeState::Running {
            return Ok(true);
        }
        if worker.activity() != Some(Activity::Idle) {
            return Ok(false);
        }
        let owed = async {
            let unanswered = Thread::ls_unanswered(worker.id(), &state.db).await?;
            let coming = Thread::ls_deliverable(worker.id(), &state.db).await?;
            Ok::<_, sqlx::Error>(!unanswered.is_empty() || !coming.is_empty())
        };
        Ok(!owed.await.map_err(|e| e.to_string())?)
    }

    /// `worker`, its PR as GitHub has it now unless it is known to be
    /// open: one opened, or merged, since the last look at it must not be
    /// missed. `None` when it had merged, which has ended the worker.
    async fn with_pr(worker: Worktree, state: &AppState) -> Result<Option<Worktree>, String> {
        if Self::open_pr(&worker).is_some() {
            return Ok(Some(worker));
        }
        let root = worker.repo_path().to_path_buf();
        let on_github = spawn_blocking(move || Remote::of(&root).is_ok())
            .await
            .map_err(|e| e.to_string())?;
        if !on_github {
            return Ok(Some(worker));
        }
        let id = worker.id();
        let looked = prs::Watch::look_one(worker, state)
            .await
            .map_err(|e| format!("its issue is closed, but its PR can't be looked at: {e}"))?;
        if let Some(why) = looked.failed.first() {
            return Err(format!(
                "its issue is closed, but its PR can't be looked at: {why}"
            ));
        }
        Worktree::find_by_id(id, &state.db)
            .await
            .map_err(|e| e.to_string())
    }

    /// Its PR, if that is for the PR watch to end it by: open, or merged
    /// with the worker still to be ended.
    fn open_pr(worker: &Worktree) -> Option<Pr> {
        worker.pr().filter(|pr| pr.state != "closed")
    }

    async fn has_changes(worker: &Worktree) -> Result<bool, String> {
        if worker.path().is_none() {
            return Ok(false); // It was never made.
        }
        let (root, branch) = (worker.repo_path().to_path_buf(), worker.branch().clone());
        spawn_blocking(move || Checkout::discover(&root)?.has_changes(&branch))
            .await
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())
    }

    /// Its issue is closed and `worker` stays, for `why`: said to its
    /// person, once, in its task thread. Its agent is not told: that would
    /// set it to work on an issue that is closed.
    async fn leave(
        mut worker: Worktree,
        now: IssueState,
        why: &str,
        state: &AppState,
        watched: &mut Watched,
    ) -> Result<(), String> {
        let db = &state.db;
        let said = |e: &dyn fmt::Display| e.to_string();
        if !worker.saw_issue(now, db).await.map_err(|e| said(&e))? {
            return Ok(());
        }
        watched.left += 1;
        let issue = worker.issue().map(IssueId::to_string).unwrap_or_default();
        let note = format!(
            "nit: {issue} is {now} in Linear, but {why}, so this worker is left as it is. To end \
             it: `nit worktree rm {} --repo {}` (`--force` discards what is uncommitted).",
            worker.branch(),
            worker.repo(),
        );
        match Thread::task_of(worker.id(), db)
            .await
            .map_err(|e| said(&e))?
        {
            Some(mut task) => task.note(&note, db).await.map_err(|e| said(&e)),
            None => {
                tracing::warn!("{}: {note}", worker.label());
                Ok(())
            }
        }
    }
}
