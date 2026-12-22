//! `worker_move_in` — a conversation had outside any worktree nit has
//! (in the repo's main checkout, or a worktree that is gone) moved into
//! a new worktree, as a worker resuming it there.

use std::path::Path;

use async_trait::async_trait;
use serde_json::Value;
use uuid::Uuid;

use nit_api::threads::Author;
use nit_api::workers::{PrMode, WorkerAttached};
use nit_api::worktrees::{Phase, WorktreeInfo};
use nit_core::checkout::WORKTREES_DIR;
use nit_core::names::{AgentName, Branch, RepoName};

use super::attach::{issue_of, resumed, CARRY_ON};
use super::spawn::{start, Task};
use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::handover;
use crate::worktrees::{choose_run, NewAgent, NewWorktree, Worktree, WorktreeError};

pub use nit_api::workers::WorkerMoveIn;

#[async_trait]
impl Procedure for WorkerMoveIn {
    fn description() -> &'static str {
        "Moves a Claude Code conversation had outside any worktree nit has (in the repo's \
         main checkout, or in a worktree that is gone) into a new worktree, as a worker \
         resuming it there. The worktree is made as a spawn makes one, on `branch` (an \
         existing branch, or a new one from `base`), setup and all. The session's transcript \
         (`session`) is looked for in the config dir of the agent's harness, else the user's \
         own, and copied (never moved) to the new worktree's place there. Its task thread \
         opens by telling it where it was and where it is now, so it reads the paths in its \
         history right, then `say`. Refused: no `session` (the answer lists those had in the \
         main checkout, newest first, to pick from), a session not found, one the harness's \
         program still runs where it was had, a branch nit already tracks. It is given its \
         issue (`issue`, else the one its branch names) and ends as any worker. Returns at \
         once with the worker `starting`; use worktree_ls to see it reach `running` or \
         `failed`."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerAttached, ProcedureError> {
        let db = &ctx.state.db;
        let repo = Repo::named(&RepoName::parse(&self.repo)?, db).await?;
        let branch = Branch::parse(&self.branch)?;
        let session = self
            .session
            .as_deref()
            .map(|id| {
                Uuid::parse_str(id.trim()).map_err(|_| {
                    ProcedureError::InvalidParams(format!("`{id}` is not a session id"))
                })
            })
            .transpose()?;
        let agent = self.agent.as_deref().map(AgentName::parse).transpose()?;
        if Worktree::find_by_branch(repo.name(), &branch, db)
            .await?
            .is_some()
        {
            return Err(WorktreeError::Taken {
                repo: repo.name().clone(),
                branch,
            }
            .into());
        }
        let config = ctx.state.config().await.map_err(ProcedureError::failed)?;
        if let Some(name) = &agent {
            config.get(name).map_err(ProcedureError::failed)?;
        }

        // The agent, and the session it resumes, brought to where the
        // worktree will be: Claude Code names a session's place by the
        // real path of where it runs.
        let paths = ctx.state.paths.clone();
        let name = repo.name().clone();
        let main = repo.path().to_path_buf();
        let place = branch.clone();
        let named = agent.clone();
        let (run, handed, to) = ProcedureError::blocking(move || {
            let main = main.canonicalize().unwrap_or(main);
            let to = main.join(WORKTREES_DIR).join(place.as_str());
            let run = choose_run(&paths, &name, named.as_ref()).map_err(ProcedureError::Failed)?;
            let id = session.map(|id| id.to_string());
            let handed = handover::session_moved(&run, &main, id.as_deref(), &to)
                .map_err(ProcedureError::Failed)?;
            Ok((run, handed, to))
        })
        .await?;
        let session = Uuid::parse_str(&handed.id).map_err(ProcedureError::internal)?;

        let issue = issue_of(self.issue.as_deref(), repo.name(), &branch, ctx).await?;
        let new = NewWorktree {
            repo: &repo,
            branch: &branch,
            base: self.base.as_deref(),
            issue: issue.as_ref().map(|issue| &issue.id),
        };
        let mut worktree = match Worktree::create(&new, db).await {
            Ok(made) => made,
            // Another spawn of the branch got there first.
            Err(WorktreeError::Taken { repo, branch }) => {
                return Err(WorktreeError::Busy { repo, branch }.into())
            }
            Err(e) => return Err(e.into()),
        };
        let pr_mode = self.pr_mode.unwrap_or(PrMode::Ready);
        let wanted = NewAgent {
            parent: None,
            pr_mode: Some(pr_mode),
            agent: agent.as_ref(),
        };
        worktree.want_agent(&wanted, Phase::Worktree, db).await?;
        worktree.record_run(&run, session, true, db).await?;

        let moved = moved(handed.moved_from.as_deref(), &to, &branch);
        let (text, author) = match &self.say {
            Some(say) => (format!("{moved}\n\n{say}"), Author::You),
            None => (format!("{moved}\n\n{CARRY_ON}"), Author::Nit),
        };
        let aside = issue.as_ref().map(|issue| {
            format!(
                "It is for the Linear issue {}: {}\n{}\n`nit issue get {}` prints the issue and \
                 the documents it links to.",
                issue.id, issue.title, issue.url, issue.id
            )
        });
        let task = Task {
            text: &text,
            author,
            aside,
        };
        start(&mut worktree, Some(task), issue.map(|i| i.id), pr_mode, ctx).await?;
        Ok(WorkerAttached {
            worker: WorktreeInfo::from(&worktree),
            session: Some(resumed(handed)),
        })
    }
}

/// What a conversation moved into a new worktree is told first: where it
/// was had, and where it carries on, so the paths in its history are
/// read right.
fn moved(from: Option<&Path>, to: &Path, branch: &Branch) -> String {
    let from = match from {
        Some(from) => format!("in {}", from.display()),
        None => "elsewhere".to_string(),
    };
    format!(
        "This conversation has moved. It was had {from}; nit has made a worktree for it, {}, on \
         the branch {branch}, and it carries on there. The paths in what came before name where \
         it was: read them as under {} now, and work only there.",
        to.display(),
        to.display()
    )
}
