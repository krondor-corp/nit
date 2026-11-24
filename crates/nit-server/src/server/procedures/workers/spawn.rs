//! `worker_spawn` — start a line of work on the server.

use async_trait::async_trait;
use serde_json::Value;

use nit_api::worktrees::{Phase, WorktreeInfo};

use super::info;
use crate::linear::{Document, Issue};
use crate::repos::Repo;
use crate::server::procedures::linear::find_issue;
use crate::server::procedures::{input_schema_of, Ctx, Procedure, ProcedureError};
use crate::worktrees::spawn::{load_agents, run, Want};
use crate::worktrees::{NewAgent, NewWorktree, Worktree, WorktreeError};

pub use nit_api::workers::WorkerSpawn;

#[async_trait]
impl Procedure for WorkerSpawn {
    fn description() -> &'static str {
        "Spawns a worker: an agent started in a multiplexer session in a worktree of a \
         registered repo on `branch`, and given `prompt`. The worktree is made if nit does \
         not already track one for the branch. With `issue`, the agent is given that Linear \
         issue and the documents it links to, and `branch` may be left out. Returns at once with the worker \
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

        // An issue brings its branch and the start of the prompt.
        let mut issue_id = None;
        let mut branch = self.branch.clone();
        let mut prompt = self.prompt.clone();
        if let Some(asked) = &self.issue {
            let (issue, documents) = find_issue(ctx, asked, None).await?;
            // It is worked in one place: the worktree it already has.
            if let Some(tracked) = Worktree::find_by_issue(db, &issue.identifier).await? {
                let same = tracked.repo() == repo.name()
                    && branch.as_deref().is_none_or(|b| b == tracked.branch());
                if !same {
                    return Err(WorktreeError::IssueTaken {
                        issue: issue.identifier,
                        repo: tracked.repo().to_string(),
                        branch: tracked.branch().to_string(),
                    }
                    .into());
                }
                branch = Some(tracked.branch().to_string());
            }
            if branch.is_none() {
                branch = Some(
                    issue
                        .branch_name
                        .clone()
                        .unwrap_or_else(|| issue.identifier.to_lowercase()),
                );
            }
            prompt = Some(brief(&issue, &documents, self.prompt.as_deref()));
            issue_id = Some(issue.identifier);
        }
        let Some(branch) = branch else {
            return Err(ProcedureError::InvalidParams(
                "give `branch`, or an `issue` to take it from".to_string(),
            ));
        };

        let agent = NewAgent {
            parent: parent.as_ref(),
            prompt: prompt.as_deref(),
            agent: self.agent.as_deref(),
        };
        // A worktree nit already tracks for the branch is used; its
        // setup is not run again.
        let (mut worktree, from) = match Worktree::find(db, repo.name(), &branch).await {
            Ok(tracked) => (tracked, Phase::Session),
            Err(WorktreeError::NotFound { .. }) => {
                let new = NewWorktree {
                    repo: &repo,
                    branch: &branch,
                    base: self.base.as_deref(),
                    issue: issue_id.as_deref(),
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
        if let Some(issue) = &issue_id {
            worktree.set_issue(db, issue).await?;
        }
        let spawned = info(&worktree);
        tokio::spawn(run(ctx.state.clone(), worktree, Want::Agent));
        Ok(spawned)
    }
}

/// What an agent is told when it is started on an issue: the issue, the
/// documents it links to, then whatever the spawn added.
fn brief(issue: &Issue, documents: &[Document], extra: Option<&str>) -> String {
    let mut text = format!(
        "You are working on the Linear issue {}: {}\n{}\n",
        issue.identifier, issue.title, issue.url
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
    text.push_str(&format!(
        "\n`nit issue show {}` prints the issue and its documents again.\n",
        issue.identifier
    ));
    if let Some(extra) = extra {
        text.push_str(&format!("\n{}\n", extra.trim()));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_started_on_an_issue_is_told_the_issue_its_documents_and_what_was_added() {
        let issue = Issue {
            id: "uuid".to_string(),
            sort_order: 0.0,
            assignee: None,
            identifier: "KRO-12".to_string(),
            title: "Sync loses edits".to_string(),
            description: Some("Edits made offline vanish.\n".to_string()),
            url: "https://linear.app/k/issue/KRO-12".to_string(),
            branch_name: None,
            state: "Todo".to_string(),
            state_type: "unstarted".to_string(),
            priority: 2,
            team: "KRO".to_string(),
            project: None,
            parent: None,
            labels: Vec::new(),
            blocked_by: Vec::new(),
            document_slugs: Vec::new(),
        };
        let documents = [Document {
            title: "Sync plan".to_string(),
            url: "https://linear.app/k/document/sync-plan-abc".to_string(),
            content: "Use a log.".to_string(),
        }];
        let text = brief(&issue, &documents, Some("Start with a failing test."));
        let order = [
            "Linear issue KRO-12: Sync loses edits",
            "Edits made offline vanish.",
            "--- Linked document: Sync plan",
            "Use a log.",
            "nit issue show KRO-12",
            "Start with a failing test.",
        ];
        let mut from = 0;
        for part in order {
            let at = text[from..]
                .find(part)
                .unwrap_or_else(|| panic!("{part}: {text}"));
            from += at;
        }
    }
}
