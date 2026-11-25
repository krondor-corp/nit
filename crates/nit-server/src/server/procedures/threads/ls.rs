//! `thread_ls` — threads, newest first.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::threads::ThreadLsOutput;
use nit_core::names::{Branch, RepoName};

use super::info;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::threads::Thread;

pub use nit_api::threads::ThreadLs;

#[async_trait]
impl Procedure for ThreadLs {
    fn description() -> &'static str {
        "Lists threads, newest first: a worker's (`repo` and `branch`), or every one."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<ThreadLsOutput, ProcedureError> {
        let db = &ctx.state.db;
        let threads = match (&self.repo, &self.branch) {
            (Some(repo), Some(branch)) => {
                Thread::ls_by_worker(&RepoName::parse(repo)?, &Branch::parse(branch)?, db).await?
            }
            (None, None) => Thread::ls(db).await?,
            _ => {
                return Err(ProcedureError::InvalidParams(
                    "give `repo` and `branch` together, or neither".to_string(),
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
