//! `worktree_strays` — the worktrees of a repo that nit does not track,
//! and the agent's sessions had in each: what could be given to it.

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use serde_json::Value;

use nit_api::worktrees::{Stray, StraySession, WorktreeStraysOutput};
use nit_core::checkout::Checkout;
use nit_core::names::{AgentName, RepoName};

use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::{choose_run, handover, Worktree};

pub use nit_api::worktrees::WorktreeStrays;

#[async_trait]
impl Procedure for WorktreeStrays {
    fn description() -> &'static str {
        "Lists a repo's worktrees that nit does not track (`git worktree list`, less the ones \
         it tracks, the main checkout, and any on a detached HEAD), each with its branch, the \
         sessions of the agent's harness had there (newest first, with what was first said \
         in each), and any program of that harness still running there. The agent is \
         `agent`, else the repo's own: the one worker_attach would resume them with. Listing \
         them tracks nothing: give one to nit with worker_attach or worktree_attach."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorktreeStraysOutput, ProcedureError> {
        let db = &ctx.state.db;
        let repo = Repo::checkout_named(&RepoName::parse(&self.repo)?, db).await?;
        let agent = self.agent.as_deref().map(AgentName::parse).transpose()?;
        if let Some(name) = &agent {
            let config = ctx.state.config().await.map_err(ProcedureError::failed)?;
            config.get(name).map_err(ProcedureError::failed)?;
        }
        let tracked: Vec<String> = Worktree::ls_by_repo(repo.name(), db)
            .await?
            .iter()
            .map(|worktree| worktree.branch().to_string())
            .collect();

        let paths = ctx.state.paths.clone();
        let name = repo.name().clone();
        let root = repo.path().to_path_buf();
        ProcedureError::blocking(move || {
            let run = choose_run(&paths, &name, agent.as_ref()).map_err(ProcedureError::Failed)?;
            let worktrees = Checkout::discover(&root)
                .and_then(|checkout| checkout.worktrees())
                .map_err(ProcedureError::failed)?;
            // git lists the main checkout first.
            let mut strays: Vec<(Option<DateTime<Utc>>, Stray)> = worktrees
                .into_iter()
                .skip(1)
                .filter_map(|worktree| {
                    let branch = worktree.branch?;
                    if tracked.contains(&branch) {
                        return None;
                    }
                    let sessions: Vec<(DateTime<Utc>, StraySession)> =
                        handover::sessions_had(&run, &worktree.path)
                            .into_iter()
                            .map(|(session, copied)| {
                                let written = DateTime::<Utc>::from(session.written);
                                let said = StraySession {
                                    id: session.id,
                                    written_at: written.to_rfc3339(),
                                    first_prompt: session.first_prompt,
                                    copied,
                                };
                                (written, said)
                            })
                            .collect();
                    let newest = sessions.first().map(|(written, _)| *written);
                    let running = handover::running_in(&run, &worktree.path)
                        .map(|(pid, program)| format!("{program} (pid {pid})"));
                    let stray = Stray {
                        path: worktree.path.display().to_string(),
                        branch,
                        head: worktree.head,
                        sessions: sessions.into_iter().map(|(_, said)| said).collect(),
                        running,
                    };
                    Some((newest, stray))
                })
                .collect();
            strays.sort_by(|(a, x), (b, y)| b.cmp(a).then_with(|| x.path.cmp(&y.path)));
            Ok(WorktreeStraysOutput {
                agent: run.agent,
                strays: strays.into_iter().map(|(_, stray)| stray).collect(),
            })
        })
        .await
    }
}
