//! `worker_attach` — a worktree made outside nit, and the agent's
//! session in it, become a worker, where they are.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;
use uuid::Uuid;

use nit_api::threads::Author;
use nit_api::workers::{PrMode, ResumedSession, WorkerAttached};
use nit_api::worktrees::WorktreeInfo;
use nit_core::names::{AgentName, Branch, IssueId, RepoName};

use super::spawn::{said_on, start, Task, Told};
use crate::server::procedures::worktrees::attach::given;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::handover::{self, SessionChoice};
use crate::worktrees::{choose_run, Attached, AttachedWorker, Worktree, WorktreeError};

pub use nit_api::workers::WorkerAttach;

/// What a worker that was resuming its session is told, when the attach
/// says nothing.
const CARRY_ON: &str = "You are now a nit worker: nit tracks this worktree, and brings you \
    what is said about your work as threads. Your task is this thread. Carry on where you \
    were, and answer it when you stop.";

/// What a new agent in a worktree given to nit is told, when the attach
/// says nothing.
const TAKE_OVER: &str = "You are a nit worker, in a worktree that was made outside nit: \
    look at what is on its branch, and carry that work on. Your task is this thread: answer \
    it when you stop.";

#[async_trait]
impl Procedure for WorkerAttach {
    fn description() -> &'static str {
        "Makes a worktree made outside nit a worker, where it is, resuming the agent's \
         session there (`session`: a Claude Code session id; omitted, the newest had \
         there) or starting a new one (`new`). A session is looked for in the config dir \
         of the agent's harness, else the user's own, and one found in the user's own is \
         copied into the harness's (the original left as it was). `path` is any directory \
         in it. Its repo must be registered; the repo's main checkout, a detached HEAD, a \
         branch nit already tracks, a session not found, and a worktree the harness's \
         program still runs in are refused. Its setup (copied files, on_create) is not run. \
         It is given its issue (`issue`, else the one its branch names) and a task thread, \
         opened with `say`, and ends as any worker: when its branch's PR merges, its \
         session, its worktree and its local branch go. Returns at once with the worker \
         `starting`; use worktree_ls to see it reach `running` or `failed`."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerAttached, ProcedureError> {
        let db = &ctx.state.db;
        let choice = match (&self.session, self.new) {
            (Some(id), false) => {
                let id = Uuid::parse_str(id.trim()).map_err(|_| {
                    ProcedureError::InvalidParams(format!("`{id}` is not a session id"))
                })?;
                Some(SessionChoice::Id(id.to_string()))
            }
            (None, false) => Some(SessionChoice::Newest),
            (None, true) => None,
            (Some(_), true) => {
                return Err(ProcedureError::InvalidParams(
                    "give the `session` to resume, or `new` for a new one: not both".to_string(),
                ))
            }
        };
        let agent = self.agent.as_deref().map(AgentName::parse).transpose()?;
        let (repo, stray) = given(&self.path, ctx).await?;

        // The agent; that nothing of its harness runs there; and the
        // session it resumes, in its harness's config dir.
        let config = ctx.state.config().await.map_err(ProcedureError::failed)?;
        if let Some(name) = &agent {
            config.get(name).map_err(ProcedureError::failed)?;
        }
        let paths = ctx.state.paths.clone();
        let name = repo.name().clone();
        let cwd = stray.path.clone();
        let (run, handed) = ProcedureError::blocking(move || {
            let run = choose_run(&paths, &name, agent.as_ref()).map_err(ProcedureError::Failed)?;
            if let Some((pid, program)) = handover::running_in(&run, &cwd) {
                return Err(ProcedureError::Failed(format!(
                    "{program} (pid {pid}) is running in {}: stop it first, so the \
                     conversation is not carried on by two at once",
                    cwd.display()
                )));
            }
            let handed = choice
                .map(|choice| handover::session_for(&run, &config, &cwd, &choice))
                .transpose()
                .map_err(ProcedureError::Failed)?;
            Ok((run, handed))
        })
        .await?;
        let session = handed
            .as_ref()
            .map(|handed| {
                Uuid::parse_str(&handed.id).map_err(|_| {
                    ProcedureError::Failed(format!(
                        "the session found, `{}`, is not named by a session id: give the \
                         `session` to resume",
                        handed.id
                    ))
                })
            })
            .transpose()?;

        let on = issue_of(self.issue.as_deref(), repo.name(), &stray.branch, ctx).await?;
        let pr_mode = self.pr_mode.unwrap_or(PrMode::Ready);
        let attached = Attached {
            repo: &repo,
            branch: &stray.branch,
            path: &stray.path,
            issue: on.as_ref().map(|on| &on.issue.id),
            worker: Some(AttachedWorker {
                run: &run,
                session: session.unwrap_or_else(Uuid::new_v4),
                used: session.is_some(),
                pr_mode,
            }),
        };
        let mut worktree = Worktree::attach(&attached, db).await?;

        let (text, author) = match (&self.say, session) {
            (Some(say), _) => (say.as_str(), Author::You),
            (None, Some(_)) => (CARRY_ON, Author::Nit),
            (None, None) => (TAKE_OVER, Author::Nit),
        };
        let aside = on.as_ref().map(|Told { issue, comments }| {
            format!(
                "It is for the Linear issue {}: {}\n{}\n`nit issue get {}` prints the issue and \
                 the documents it links to.\n{}",
                issue.id,
                issue.title,
                issue.url,
                issue.id,
                said_on(comments)
            )
        });
        let task = Task {
            text,
            author,
            aside,
        };
        start(&mut worktree, Some(task), on.as_ref(), pr_mode, ctx).await?;
        Ok(WorkerAttached {
            worker: WorktreeInfo::from(&worktree),
            session: handed.map(|handed| ResumedSession {
                id: handed.id,
                newest: handed.newest,
                file: handed.file.map(|file| file.display().to_string()),
                written_at: handed
                    .written
                    .map(|at| DateTime::<Utc>::from(at).to_rfc3339()),
                first_prompt: handed.first_prompt,
                copied_from: handed.copied_from.map(|file| file.display().to_string()),
            }),
        })
    }
}

/// The issue a worktree given to nit is for: the one `asked`, which must
/// be one Linear has; else the one its branch names, if Linear has it.
/// Either is refused if another worktree is for it. With what has been
/// said on it.
async fn issue_of(
    asked: Option<&str>,
    repo: &RepoName,
    branch: &Branch,
    ctx: &Ctx<'_>,
) -> Result<Option<Told>, ProcedureError> {
    let find = |id: IssueId| async move {
        let linear = ctx.state.linear_in_repo(repo, id.team()).await?;
        let Some(issue) = linear.issue(&id).await? else {
            return Err(ProcedureError::Failed(format!("no issue `{id}` in Linear")));
        };
        let comments = linear.comments_on(&id).await?;
        Ok(Told { issue, comments })
    };
    let on = match asked {
        Some(asked) => find(IssueId::parse(asked)?).await?,
        None => {
            let Some(id) = IssueId::in_branch(branch.as_str()) else {
                return Ok(None);
            };
            match find(id).await {
                Ok(on) => on,
                Err(e) => {
                    tracing::info!("{repo} {branch}: attached with no issue: {e}");
                    return Ok(None);
                }
            }
        }
    };
    if let Some(tracked) = Worktree::find_by_issue(&on.issue.id, &ctx.state.db).await? {
        return Err(WorktreeError::IssueTaken {
            issue: on.issue.id,
            repo: tracked.repo().clone(),
            branch: tracked.branch().clone(),
        }
        .into());
    }
    Ok(Some(on))
}
