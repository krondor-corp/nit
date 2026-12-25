//! `worker_spawn` — start a line of work on the server.

use async_trait::async_trait;
use serde_json::Value;
use tokio::task::spawn_blocking;

use nit_api::threads::Author;
use nit_api::workers::PrMode;
use nit_api::worktrees::{Phase, WorktreeInfo};
use nit_core::config::Home;
use nit_core::names::{AgentName, Branch, IssueId, RepoName};

use crate::linear::{Comment, Document, Issue};
use crate::repos::{Declarations, Repo};
use crate::server::procedures::linear::Found;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::tasks::StartIssue;
use crate::threads::{Anchor, NewThread, Said, Thread};
use crate::worktrees::{
    check_start, IssueTold, NewAgent, NewWorktree, Want, Worktree, WorktreeError,
};

pub use nit_api::workers::WorkerSpawn;

#[async_trait]
impl Procedure for WorkerSpawn {
    fn description() -> &'static str {
        "Spawns a worker: an agent started in a multiplexer session in a worktree of a \
         registered repo on `branch`, and given `prompt`. The worktree is made if nit does \
         not already track one for the branch. With `issue`, the agent is given that Linear \
         issue and the documents it links to, and `branch` may be left out. Returns at once with the worker \
         `starting`; setup carries on in the background, so use worker_ls to see it reach \
         `running` or `failed`. A branch has at most one worker, which lasts until it is \
         removed: a spawn on a branch whose worker's session ended resumes that session, \
         with `prompt`. \
         `repo` may be a profile's home (repo_ls: one with `home_of`), for work that belongs to \
         no repo: the agent is started in that directory, with no worktree, branch or PR, beside \
         whoever else is at work there, and `branch` is the worker's name (the issue's id, if \
         left out). \
         `agent` picks one of the agents configured on the server's machine."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorktreeInfo, ProcedureError> {
        let db = &ctx.state.db;
        let repo = place(&self, ctx).await?;
        let in_home = repo.home_of().is_some();
        let parent = match &self.parent {
            Some(branch) => {
                Some(Worktree::tracked(repo.name(), &Branch::parse(branch)?, db).await?)
            }
            None => None,
        };
        // Looked up now, so a name that isn't there is refused before
        // anything is made.
        let agent = self.agent.as_deref().map(AgentName::parse).transpose()?;
        if let Some(name) = &agent {
            let config = ctx.state.config().await.map_err(ProcedureError::failed)?;
            config.get(name).map_err(ProcedureError::failed)?;
        }
        let mut branch = self.branch.as_deref().map(Branch::parse).transpose()?;

        // An issue brings its branch and the start of the prompt.
        let mut on = None;
        let mut prompt = self.prompt.clone();
        if let Some(asked) = &self.issue {
            let id = IssueId::parse(asked)?;
            let linear = ctx.state.linear_in_repo(repo.name(), id.team()).await?;
            let (issue, documents) = Found::find(&linear, &id).await?;
            let comments = linear.comments_on(&id).await?;
            // It is worked in one place: the worktree it already has.
            if let Some(tracked) = Worktree::find_by_issue(&issue.id, db).await? {
                let same = tracked.repo() == repo.name()
                    && branch.as_ref().is_none_or(|b| b == tracked.branch());
                if !same {
                    return Err(WorktreeError::IssueTaken {
                        issue: issue.id,
                        repo: tracked.repo().clone(),
                        branch: tracked.branch().clone(),
                    }
                    .into());
                }
                branch = Some(tracked.branch().clone());
            }
            if branch.is_none() {
                // Linear's name for it, else the id itself; in a home,
                // which has no branches, always the id.
                let named = issue.branch_name.clone().filter(|_| !in_home);
                let named = named.unwrap_or_else(|| issue.id.to_string().to_lowercase());
                branch = Some(Branch::parse(&named)?);
            }
            prompt = Some(brief(&issue, &documents, &comments, self.prompt.as_deref()));
            on = Some(Told { issue, comments });
        }
        let Some(branch) = branch else {
            return Err(ProcedureError::InvalidParams(
                "give `branch`, or an `issue` to take it from".to_string(),
            ));
        };
        if in_home && branch == Home::standing() {
            return Err(ProcedureError::InvalidParams(format!(
                "`{branch}` is the standing worker of `{}`, which is started by saying something \
                 to it: give this one another name",
                repo.name()
            )));
        }

        // A worktree nit already tracks for the branch is used; its
        // setup is not run again.
        let tracked = Worktree::find_by_branch(repo.name(), &branch, db).await?;
        // What would start is checked before anything changes: no worker
        // starts in a harness without nit's hooks.
        let paths = ctx.state.paths.clone();
        let name = repo.name().clone();
        let run = tracked.as_ref().and_then(Worktree::run);
        let named = agent.clone();
        spawn_blocking(move || check_start(&paths, &name, run.as_ref(), named.as_ref()))
            .await
            .map_err(ProcedureError::internal)?
            .map_err(ProcedureError::Failed)?;
        let (mut worktree, from) = match tracked {
            Some(tracked) => {
                // Its worker continues as it was started.
                if let (Some(run), Some(name)) = (tracked.run(), &agent) {
                    if run.agent != name.as_str() {
                        return Err(ProcedureError::Failed(format!(
                            "{}/{}'s worker runs `{}` and is resumed in it; to start one that \
                             runs `{name}`, remove it first",
                            tracked.repo(),
                            tracked.branch(),
                            run.agent
                        )));
                    }
                }
                (tracked, Phase::Session)
            }
            None => {
                let new = NewWorktree {
                    repo: &repo,
                    branch: &branch,
                    base: self.base.as_deref(),
                    issue: on.as_ref().map(|on| &on.issue.id),
                };
                match Worktree::create(&new, db).await {
                    // A home is there already: straight to the session.
                    Ok(made) if in_home => (made, Phase::Session),
                    Ok(made) => (made, Phase::Worktree),
                    // Another spawn of the branch got there first.
                    Err(WorktreeError::Taken { repo, branch }) => {
                        return Err(WorktreeError::Busy { repo, branch }.into())
                    }
                    Err(e) => return Err(e.into()),
                }
            }
        };
        // The mode the spawn names, else what the worker has (`ready`
        // for a new one).
        let pr_mode = self.pr_mode.unwrap_or_else(|| worktree.pr_mode());
        // The worker is taken before anything is written for it: a spawn
        // that is refused (it is busy) leaves nothing said to its agent.
        let wanted = NewAgent {
            parent: parent.as_ref(),
            pr_mode: self.pr_mode,
            agent: agent.as_ref(),
        };
        worktree.want_agent(&wanted, from, db).await?;
        let task = prompt.as_deref().map(|text| Task {
            text,
            author: if on.is_some() {
                Author::Nit
            } else {
                Author::You
            },
            aside: None,
        });
        start(&mut worktree, task, on.as_ref(), pr_mode, ctx).await?;
        Ok(WorktreeInfo::from(&worktree))
    }
}

/// Where `spawn`'s worker is to work: a checkout, or a profile's home,
/// there and as the config has it now.
async fn place(spawn: &WorkerSpawn, ctx: &Ctx<'_>) -> Result<Repo, ProcedureError> {
    let db = &ctx.state.db;
    let repo = Repo::named(&RepoName::parse(&spawn.repo)?, db).await?;
    let Some(profile) = repo.home_of() else {
        return Ok(repo);
    };
    if spawn.base.is_some() {
        return Err(ProcedureError::InvalidParams(format!(
            "base: `{}` is a profile's home, with no branches: there is nothing to fork from",
            repo.name()
        )));
    }
    let config = ctx.state.config().await.map_err(ProcedureError::failed)?;
    let home = config
        .profile(profile)
        .map_err(ProcedureError::failed)?
        .home()
        .ok_or_else(|| {
            ProcedureError::Failed(format!(
                "the profile `{profile}` has no `home` in the config any more: nothing is \
                 started there"
            ))
        })?;
    Declarations::open(profile, home, db)
        .await
        .map_err(ProcedureError::Failed)
}

/// What a worker is told as it starts: its task thread is opened with
/// `text`, said by `author`; the agent is given that, then `aside`, then
/// what nit says of the thread and, in a worktree, of its PR.
pub(super) struct Task<'a> {
    pub text: &'a str,
    pub author: Author,
    /// Told to the agent, not kept in the thread.
    pub aside: Option<String>,
}

/// The issue a worker is started on, and what had been said on it: what
/// its agent is told as it starts.
pub(super) struct Told {
    pub issue: Issue,
    pub comments: Vec<Comment>,
}

/// Start the agent of a worker just taken (`starting`), told `task` if
/// there is one, `on` an issue: its task thread, its setup job, and Linear
/// told someone is on the issue. A worker whose setup could not be queued
/// has failed: nothing would ever move it on.
pub(super) async fn start(
    worktree: &mut Worktree,
    task: Option<Task<'_>>,
    on: Option<&Told>,
    pr_mode: PrMode,
    ctx: &Ctx<'_>,
) -> Result<(), ProcedureError> {
    let db = &ctx.state.db;
    let queued = async {
        // The task is a thread on the worker, opened with what the agent
        // is told; a worker that has one says it there.
        let (prompt, mut thread) = match &task {
            Some(task) => {
                let thread = task_thread(worktree, task.text, task.author, ctx).await?;
                let mut prompt = task.text.to_string();
                if let Some(aside) = &task.aside {
                    prompt.push_str(&format!("\n\n{aside}"));
                }
                prompt.push_str(&format!("\n\n{}", task_line(&thread)));
                // In a home there is no branch to open one for.
                if worktree.home_of().is_none() {
                    prompt.push_str(&format!("\n\n{}", pr_line(pr_mode)));
                }
                (Some(prompt), Some(thread))
            }
            None => (None, None),
        };
        if let Some(thread) = &mut thread {
            thread.given_at_start(db).await?;
        }
        if let Some(Told { issue, comments }) = on {
            let told = IssueTold::of(&issue.title, issue.description.as_deref(), comments);
            worktree
                .set_issue(&issue.id, issue.state, &told, db)
                .await?;
        }
        worktree
            .queue_set_up(Want::Agent { prompt }, ctx.state)
            .await?;
        Ok::<(), ProcedureError>(())
    }
    .await;
    if let Err(error) = queued {
        let why = format!("its setup was never started: {error}");
        if let Err(e) = worktree.fail(&why, db).await {
            tracing::warn!(
                "{}: {why} (and it could not be marked failed: {e})",
                worktree.label()
            );
        }
        return Err(error);
    }
    // Someone is on it now: Linear says so. Queued once the worker is, so
    // an issue is never left started with nobody on it.
    if let Some(Told { issue, .. }) = on {
        let move_it = StartIssue {
            repo: worktree.repo().clone(),
            issue: issue.id.clone(),
        };
        if let Err(e) = ctx.state.tasks.push(move_it).await {
            tracing::warn!("a worker is on it, but it will not be moved in Linear: {e}");
        }
    }
    Ok(())
}

/// The worker's task thread, opened with `text` by `author`; or, when it
/// has one, `text` said in it.
async fn task_thread(
    worktree: &Worktree,
    text: &str,
    author: Author,
    ctx: &Ctx<'_>,
) -> Result<Thread, ProcedureError> {
    let db = &ctx.state.db;
    if let Some(mut thread) = Thread::task_of(worktree.id(), db).await? {
        thread.follow_up(&Said::just(author, text), db).await?;
        return Ok(thread);
    }
    let new = NewThread {
        task: true,
        ..NewThread::in_nit(worktree, Anchor::Worker, author, text)
    };
    Ok(Thread::create(&new, db).await?)
}

/// What the agent is told of its PR, after its task.
fn pr_line(mode: PrMode) -> &'static str {
    match mode {
        PrMode::Ready => {
            "nit: when the work is ready, open a pull request for this branch, ready for \
             review (`gh pr create`). nit brings you its review comments, failing checks and \
             conflicts while it is open."
        }
        PrMode::Draft => {
            "nit: when the work is ready, open a pull request for this branch as a draft (`gh \
             pr create --draft`). nit brings you its review comments, failing checks and \
             conflicts while it is a draft; once a person marks it ready for review, it is \
             theirs."
        }
    }
}

/// What the agent is told of its task thread, after its prompt.
fn task_line(thread: &Thread) -> String {
    format!(
        "nit: this task is thread {}. Answer it before you stop, as you would any thread: \
         thread_say with what you did, or a question; thread_close (resolved) when it is \
         done.",
        thread.id()
    )
}

/// What an agent is told when it is started on an issue: the issue, the
/// documents it links to, what people have said on it, then whatever the
/// spawn added.
fn brief(
    issue: &Issue,
    documents: &[Document],
    comments: &[Comment],
    extra: Option<&str>,
) -> String {
    let mut text = format!(
        "You are working on the Linear issue {}: {}\n{}\n",
        issue.id, issue.title, issue.url
    );
    if let Some(description) = &issue.description {
        text.push_str(&format!("\n{}\n", description.trim()));
    }
    for document in documents {
        text.push_str(&format!(
            "\n--- Linked document: {} ({}) ---\n{}\n",
            document.title,
            document.url,
            document.content.trim()
        ));
    }
    text.push_str(&said_on(comments));
    text.push_str(&format!(
        "\n`nit issue get {}` prints the issue and its documents again.\n",
        issue.id
    ));
    if let Some(extra) = extra {
        text.push_str(&format!("\n{}\n", extra.trim()));
    }
    text
}

/// What people have said on an issue, oldest first, for its agent; empty
/// if nobody has. Bots and integrations are left out.
pub(super) fn said_on(comments: &[Comment]) -> String {
    let mut text = String::new();
    for comment in comments {
        if let Some(by) = &comment.by {
            text.push_str(&format!(
                "\n--- Comment by {by} ({}) ---\n{}\n",
                comment.at.format("%Y-%m-%d %H:%M UTC"),
                comment.text()
            ));
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use chrono::{TimeZone, Utc};
    use nit_api::linear::IssueState;
    use nit_core::names::TeamKey;

    use super::*;

    #[test]
    fn an_agent_started_on_an_issue_is_told_the_issue_its_documents_its_comments_and_what_was_added(
    ) {
        let issue = Issue {
            uuid: "uuid".to_string(),
            id: IssueId::parse("KRO-12").unwrap(),
            title: "Sync loses edits".to_string(),
            description: Some("Edits made offline vanish.\n".to_string()),
            url: "https://linear.app/k/issue/KRO-12".to_string(),
            branch_name: None,
            state: IssueState::Unstarted,
            priority: 2,
            sort_order: 0.0,
            assignee: None,
            team: TeamKey::parse("KRO").unwrap(),
            project: None,
            parent: None,
            labels: Vec::new(),
            blocked_by: Vec::new(),
            documents: Vec::new(),
        };
        let documents = [Document {
            title: "Sync plan".to_string(),
            url: "https://linear.app/k/document/sync-plan-abc".to_string(),
            content: "Use a log.".to_string(),
        }];
        let comment = |by: Option<&str>, body: &str, quoted: Option<&str>| Comment {
            id: body.to_string(),
            by: by.map(str::to_string),
            body: body.to_string(),
            quoted: quoted.map(str::to_string),
            at: Utc.with_ymd_and_hms(2026, 12, 24, 9, 30, 0).unwrap(),
        };
        let comments = [
            comment(Some("Bob"), "Only on Android.", None),
            comment(None, "A PR was linked.", None),
            comment(Some("Ada"), "All of them?", Some("Edits made offline")),
        ];
        let text = brief(
            &issue,
            &documents,
            &comments,
            Some("Start with a failing test."),
        );
        let order = [
            "Linear issue KRO-12: Sync loses edits",
            "Edits made offline vanish.",
            "--- Linked document: Sync plan",
            "Use a log.",
            "--- Comment by Bob (2026-12-24 09:30 UTC) ---\nOnly on Android.",
            "--- Comment by Ada (2026-12-24 09:30 UTC) ---\n> Edits made offline\n\nAll of them?",
            "nit issue get KRO-12",
            "Start with a failing test.",
        ];
        let mut from = 0;
        for part in order {
            let at = text[from..]
                .find(part)
                .unwrap_or_else(|| panic!("{part}: {text}"));
            from += at;
        }
        assert!(!text.contains("A PR was linked."), "{text}");
    }
}
