//! `repo_issues` — a project's open issues, and what pickup would do
//! with each: what a person picks from to start one.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::pickup::PickupProject;

use crate::pickup::Surveyed;
use crate::server::procedures::linear::project_of;
use crate::server::procedures::pickup::board;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};

pub use nit_api::repos::RepoIssues;

#[async_trait]
impl Procedure for RepoIssues {
    fn description() -> &'static str {
        "Lists a project's open Linear issues (triage, backlog, unstarted and started), from \
         the team and Linear project its config names, in board order: the `project` named, \
         or the one project of the `repo` named (a repo with several says to name one). Each \
         says what pickup would do with it: a rule takes it (which, for which agent), it is \
         blocked, nit already tracks a worktree for it, no rule matches, or it is not \
         unstarted and so never picked up. Also the project's pickup rules, each by its name \
         (`rule` on issue_new takes it), in the order they are tried. `repo` may be a \
         profile's home, where a project's issues are worked there. A project whose repo is \
         not on this machine says so in `away`: its issues are filed, never spawned for. One \
         Linear can't be read for says why in `error`."
    }

    fn input_schema() -> Value {
        input_schema_of::<Self>()
    }

    async fn run(self, ctx: &Ctx<'_>) -> Result<PickupProject, ProcedureError> {
        let config = ctx.state.config().await.map_err(ProcedureError::failed)?;
        let project = project_of(&config, self.project.as_deref(), self.repo.as_deref())?;
        let surveyed = Surveyed::board(project, ctx.state).await;
        let mut board = board(surveyed, Some(project));
        // What a new issue can be filed in; none when Linear can't say.
        if let Ok(linear) = ctx.state.linear(&project.profile).await {
            if let Ok(found) = linear.states(&project.team).await {
                board.states = found;
            }
        }
        Ok(board)
    }
}
