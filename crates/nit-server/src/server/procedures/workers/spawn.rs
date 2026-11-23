//! `worker_spawn` — start a line of work on the server.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::workers::WorkerInfo;

use super::info;
use crate::repos::Repo;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::workers::spawn::{load_agents, run};
use crate::workers::{NewWorker, Worker};

pub use nit_api::workers::WorkerSpawn;

#[async_trait]
impl Procedure for WorkerSpawn {
    fn description() -> &'static str {
        "Spawns a worker: a worktree of a registered repo on `branch`, with an agent started in \
         a multiplexer session there and given `prompt`. Returns at once with the worker \
         `starting`; setup carries on in the background, so use worker_ls to see it reach \
         `running` or `failed`. A branch has at most one worker. \
         `agent` picks one of the agents configured on the server's machine."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<WorkerInfo, ProcedureError> {
        let db = &ctx.state.db;
        let workspace = ctx.workspace.id();
        let repo = Repo::find(db, workspace, &self.repo).await?;
        let parent = match &self.parent {
            Some(branch) => Some(Worker::find(db, workspace, repo.name(), branch).await?),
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
        let worker = Worker::create(
            db,
            &NewWorker {
                repo: &repo,
                branch: &self.branch,
                base: self.base.as_deref(),
                parent: parent.as_ref(),
                prompt: self.prompt.as_deref(),
                agent: self.agent.as_deref(),
                mux: ctx.state.mux.name(),
            },
        )
        .await?;
        let spawned = info(&worker);
        tokio::spawn(run(ctx.state.clone(), worker));
        Ok(spawned)
    }
}
