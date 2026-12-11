//! `thread_ls` — threads, newest first. An agent lists only its own
//! worker's.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::ThreadLsOutput;
use nit_core::names::{Branch, RepoName};

use super::info;
use crate::server::procedures::{input_schema_of, Caller, Ctx, Procedure, ProcedureError};
use crate::threads::Thread;

pub use nit_api::threads::ThreadLs;

#[async_trait]
impl Procedure for ThreadLs {
    fn description() -> &'static str {
        "Lists threads, newest first, each with what it is on and everything said in it. \
         From the agent: its own worker's threads, the ones it can answer (give no `repo` or \
         `branch`). From a person: a worker's (`repo` and `branch`), a repo's (`repo`), or \
         every one."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadLsOutput, ProcedureError> {
        let db = &ctx.state.db;
        let threads = match (ctx.caller, &self.repo, &self.branch) {
            (Caller::Agent(Some(worker)), None, None) => Thread::ls_by_worktree(worker, db).await?,
            (Caller::Agent(Some(_)), _, _) => {
                return Err(ProcedureError::InvalidParams(
                    "an agent lists only its own worker's threads: give no `repo` or `branch`"
                        .to_string(),
                ))
            }
            (Caller::Agent(None), _, _) => {
                return Err(ProcedureError::Failed(
                    "this session is not a nit worker's: it has no threads to list".to_string(),
                ))
            }
            (Caller::Person, Some(repo), Some(branch)) => {
                Thread::ls_by_worker(&RepoName::parse(repo)?, &Branch::parse(branch)?, db).await?
            }
            (Caller::Person, Some(repo), None) => {
                Thread::ls_by_repo(&RepoName::parse(repo)?, db).await?
            }
            (Caller::Person, None, None) => Thread::ls(db).await?,
            (Caller::Person, None, Some(_)) => {
                return Err(ProcedureError::InvalidParams(
                    "a `branch` is in a `repo`: give both".to_string(),
                ))
            }
        };
        let mut listed = Vec::new();
        for thread in &threads {
            listed.push(info(thread, db).await?);
        }
        Ok(ThreadLsOutput { threads: listed })
    }
}
