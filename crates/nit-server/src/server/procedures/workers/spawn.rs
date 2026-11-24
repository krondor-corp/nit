//! `worker_spawn` — start a line of work on the server.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::worktrees::{Phase, WorktreeInfo};

use super::info;
use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::spawn::{load_agents, run, Want};
use crate::worktrees::{NewAgent, NewWorktree, Worktree, WorktreeError};

pub use nit_api::workers::WorkerSpawn;

#[async_trait]
impl Procedure for WorkerSpawn {
    fn description() -> &'static str {
        "Spawns a worker: an agent started in a multiplexer session in a worktree of a \
         registered repo on `branch`, and given `prompt`. The worktree is made if nit does \
         not already track one for the branch. Returns at once with the worker \
         `starting`; setup carries on in the background, so use worker_ls to see it reach \
         `running` or `failed`. A branch has at most one worker. \
         `agent` picks one of the agents configured on the server's machine."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorktreeInfo, ProcedureError> {
        let db = &ctx.state.db;
        let repo = Repo::find(db, &self.repo).await?;
        let parent = match &self.parent {
            Some(branch) => Some(Worktree::find(db, repo.name(), branch).await?),
            None => None,
        };
        // Looked up now, so a name that isn't there is refused before
        // anything is made.
        if let Some(name) = &self.agent {
            let agents = load_agents(ctx.state)
                .await
                .map_err(|e| ProcedureError::Failed(e.to_string()))?;
            agents
                .get(name)
                .map_err(|e| ProcedureError::Failed(e.to_string()))?;
        }
        let agent = NewAgent {
            parent: parent.as_ref(),
            prompt: self.prompt.as_deref(),
            agent: self.agent.as_deref(),
        };
        // A worktree nit already tracks for the branch is used; its
        // setup is not run again.
        let (mut worktree, from) = match Worktree::find(db, repo.name(), &self.branch).await {
            Ok(tracked) => (tracked, Phase::Session),
            Err(WorktreeError::NotFound { .. }) => {
                let new = NewWorktree {
                    repo: &repo,
                    branch: &self.branch,
                    base: self.base.as_deref(),
                };
                match Worktree::create(db, &new).await {
                    Ok(made) => (made, Phase::Worktree),
                    // Another spawn of the branch got there first.
                    Err(WorktreeError::Taken { repo, branch }) => {
                        return Err(WorktreeError::Busy { repo, branch }.into())
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            Err(e) => return Err(e.into()),
        };
        worktree.want_agent(db, &agent, from).await?;
        let spawned = info(&worktree);
        tokio::spawn(run(ctx.state.clone(), worktree, Want::Agent));
        Ok(spawned)
    }
}
