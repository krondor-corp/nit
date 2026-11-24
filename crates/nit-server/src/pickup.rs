//! Pickup: taking issues on without being asked.
//!
//! A [`Survey`] looks at each repo that has rules, reads its unstarted
//! issues from Linear in the order they sit on the board, and decides
//! what would happen to each. [`Survey::act`] does it: it spawns the
//! issues a rule takes, up to the cap, and moves each to started in
//! Linear. [`PickupService`] takes a survey and acts on it, on a timer.
//!
//! What is eligible is fixed: an issue in a state of the `unstarted`
//! kind, with nothing open blocking it, that nit does not already track
//! a worktree for. Rules only say which agent gets it
//! (`nit_core::pickup`).

use std::time::Duration;

use tokio::sync::watch;
use uuid::Uuid;

use nit_api::workers::WorkerSpawn;
use nit_core::config::{Candidate, Priority, RepoRules};
use nit_core::names::{AgentName, Branch, IssueId, RepoName};

use crate::linear::{Connection, Issue, IssueFilter};
use crate::repos::Repo;
use crate::runtime::Service;
use crate::server::procedures::{Ctx, Procedure};
use crate::state::AppState;
use crate::worktrees::Worktree;

/// The kind of state an issue must be in to be picked up.
const ELIGIBLE: &str = "unstarted";

/// What would happen to an issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// A rule takes it: which one (counting from 1), and for which agent.
    Take { rule: usize, agent: AgentName },
    /// Something open blocks it.
    Blocked(Vec<IssueId>),
    /// nit already tracks a worktree for it, on this branch.
    Tracked(Branch),
    /// No rule matches.
    NoRule,
}

/// An issue, and what a survey decided about it.
#[derive(Debug, Clone)]
pub struct Considered {
    pub issue: Issue,
    pub decision: Decision,
}

/// One repo's part of a survey.
#[derive(Debug, Clone)]
pub struct Surveyed {
    pub repo: RepoName,
    /// Why the repo could not be looked at, if it couldn't.
    pub error: Option<String>,
    /// In the order Linear has them on the board.
    pub issues: Vec<Considered>,
}

impl Surveyed {
    /// Look at `repo`: its unstarted issues, in board order, and what
    /// its `rules` make of each.
    async fn of(
        repo: &RepoName,
        rules: &RepoRules,
        state: &AppState,
    ) -> Result<Vec<Considered>, String> {
        let db = &state.db;
        let said = |e: &dyn std::fmt::Display| e.to_string();
        Repo::named(repo, db).await.map_err(|e| said(&e))?;
        let Some(team) = rules.team.clone() else {
            return Err(format!("repos.{repo} has no Linear `team`"));
        };
        let linear = Connection::pick(rules.linear.as_ref(), db)
            .await
            .map_err(|e| said(&e))?
            .open(&state.environment.linear_url);
        let me = linear.viewer().await.map_err(|e| said(&e))?;
        let wanted = IssueFilter {
            projects: rules.project.iter().cloned().collect(),
            state_types: vec![ELIGIBLE.to_string()],
            ..IssueFilter::team(team)
        };
        let mut issues = linear.issues(&wanted).await.map_err(|e| said(&e))?;
        issues.sort_by(|a, b| a.sort_order.total_cmp(&b.sort_order));

        let mut considered = Vec::new();
        for issue in issues {
            let tracked = Worktree::find_by_issue(&issue.id, db)
                .await
                .map_err(|e| said(&e))?;
            let decision = if let Some(worktree) = tracked {
                Decision::Tracked(worktree.branch().clone())
            } else if issue.is_blocked() {
                Decision::Blocked(issue.open_blockers().cloned().collect())
            } else {
                let candidate = Candidate {
                    labels: &issue.labels,
                    priority: Priority::from_linear(issue.priority),
                    assignee: issue.assignee.as_ref(),
                    me: &me.id,
                };
                match rules.rule_for(&candidate) {
                    Some((rule, taken_by)) => Decision::Take {
                        rule,
                        agent: taken_by.agent.clone(),
                    },
                    None => Decision::NoRule,
                }
            };
            considered.push(Considered { issue, decision });
        }
        Ok(considered)
    }
}

/// An issue a worker was started on.
#[derive(Debug, Clone)]
pub struct Started {
    pub repo: RepoName,
    pub issue: IssueId,
    pub branch: String,
    pub agent: AgentName,
    /// What went wrong moving it in Linear, if that did. The worker is
    /// running either way.
    pub not_moved: Option<String>,
}

/// What acting on a survey did.
#[derive(Debug, Clone, Default)]
pub struct Acted {
    pub started: Vec<Started>,
    /// Issues a rule takes that there was no room for.
    pub waiting: Vec<IssueId>,
    /// Spawns that were refused, as `issue: why`.
    pub failed: Vec<String>,
}

/// What pickup sees, and how much room it has.
#[derive(Debug, Clone)]
pub struct Survey {
    pub max_workers: u32,
    /// Picked-up workers that are starting or running now.
    pub active: u32,
    /// The repos that have rules.
    pub repos: Vec<Surveyed>,
}

impl Survey {
    /// Look at every repo that has rules. Changes nothing.
    pub async fn take(state: &AppState) -> Result<Self, String> {
        let config = state.config().await.map_err(|e| e.to_string())?;
        let pickup = config.pickup();
        let active = Worktree::count_picked_up(&state.db)
            .await
            .map_err(|e| e.to_string())?;
        let mut repos = Vec::new();
        for (repo, rules) in &pickup.repos {
            if rules.pickup.is_empty() {
                continue;
            }
            let (issues, error) = match Surveyed::of(repo, rules, state).await {
                Ok(issues) => (issues, None),
                Err(error) => (Vec::new(), Some(error)),
            };
            repos.push(Surveyed {
                repo: repo.clone(),
                error,
                issues,
            });
        }
        Ok(Self {
            max_workers: pickup.max_workers,
            active,
            repos,
        })
    }

    /// Start a worker on each issue a rule takes, in order, while there
    /// is room under the cap.
    pub async fn act(self, state: &AppState) -> Acted {
        let mut room = self.max_workers.saturating_sub(self.active);
        let mut acted = Acted::default();
        for repo in &self.repos {
            for considered in &repo.issues {
                let Decision::Take { agent, .. } = &considered.decision else {
                    continue;
                };
                let issue = &considered.issue;
                if room == 0 {
                    acted.waiting.push(issue.id.clone());
                    continue;
                }
                match Self::start(&repo.repo, issue, agent, state).await {
                    Ok(started) => {
                        room -= 1;
                        acted.started.push(started);
                    }
                    Err(why) => acted.failed.push(format!("{}: {why}", issue.id)),
                }
            }
        }
        acted
    }

    /// Start `agent` on `issue` in `repo`, and move the issue to
    /// started. Moved once a worker is on it, so an issue is never left
    /// started with nobody working it.
    async fn start(
        repo: &RepoName,
        issue: &Issue,
        agent: &AgentName,
        state: &AppState,
    ) -> Result<Started, String> {
        // The same call a person's `nit spawn --issue` makes.
        let spawn = WorkerSpawn {
            repo: repo.to_string(),
            issue: Some(issue.id.to_string()),
            agent: Some(agent.to_string()),
            ..WorkerSpawn::default()
        };
        let spawned = spawn.run(&Ctx { state }).await.map_err(|e| e.to_string())?;
        if let Ok(id) = Uuid::parse_str(&spawned.id) {
            match Worktree::find_by_id(id, &state.db).await {
                Ok(Some(mut worktree)) => {
                    if let Err(e) = worktree.mark_picked_up(&state.db).await {
                        tracing::warn!("could not record {} as picked up: {e}", issue.id);
                    }
                }
                Ok(None) => {}
                Err(e) => tracing::warn!("could not record {} as picked up: {e}", issue.id),
            }
        }
        Ok(Started {
            repo: repo.clone(),
            issue: issue.id.clone(),
            branch: spawned.branch,
            agent: agent.clone(),
            not_moved: Self::move_to_started(repo, issue, state).await.err(),
        })
    }

    async fn move_to_started(
        repo: &RepoName,
        issue: &Issue,
        state: &AppState,
    ) -> Result<(), String> {
        let config = state.config().await.map_err(|e| e.to_string())?;
        let linear = config
            .pickup()
            .repos
            .get(repo)
            .and_then(|r| r.linear.clone());
        Connection::pick(linear.as_ref(), &state.db)
            .await
            .map_err(|e| e.to_string())?
            .open(&state.environment.linear_url)
            .start(issue)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Takes a survey and acts on it, on a timer, for as long as the daemon
/// runs.
pub struct PickupService;

impl PickupService {
    /// One look: nothing is asked of Linear when no repo has rules.
    async fn tick(state: &AppState) -> Result<(), String> {
        let config = state.config().await.map_err(|e| e.to_string())?;
        if !config.pickup().is_on() {
            return Ok(());
        }
        let acted = Survey::take(state).await?.act(state).await;
        for started in &acted.started {
            tracing::info!(
                "pickup: {} -> {} in {} on {}",
                started.issue,
                started.agent,
                started.repo,
                started.branch
            );
            if let Some(why) = &started.not_moved {
                tracing::warn!("pickup: {} was not moved in Linear: {why}", started.issue);
            }
        }
        for failed in &acted.failed {
            tracing::warn!("pickup: {failed}");
        }
        Ok(())
    }
}

#[async_trait::async_trait]
impl Service for PickupService {
    type State = AppState;

    const NAME: &'static str = "pickup";

    async fn run(state: AppState, mut shutdown_rx: watch::Receiver<()>) {
        let every = Duration::from_secs(state.environment.pickup_interval_secs.max(1));
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => return,
                _ = tokio::time::sleep(every) => {}
            }
            if let Err(e) = Self::tick(&state).await {
                tracing::warn!("pickup: {e}");
            }
        }
    }
}
