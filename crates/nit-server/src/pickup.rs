//! Pickup: taking issues on without being asked.
//!
//! A [`Survey`] looks at each repo that has rules, reads its unstarted
//! issues from Linear in the order they sit on the board, and decides
//! what would happen to each. [`Survey::act`] does it: it spawns the
//! issues a rule takes, up to the cap, and queues moving each to started
//! in Linear. The [`PickUp`](crate::tasks::PickUp) job takes a survey and
//! acts on it, and the scheduler enqueues one on a timer.
//!
//! What is eligible is fixed: an issue in a state of the `unstarted`
//! type, with nothing open blocking it, that nit does not already track
//! a worktree for. Rules only say which agent gets it
//! (`nit_core::pickup`).

use uuid::Uuid;

use nit_api::linear::IssueState;
use nit_api::workers::{PrMode, WorkerSpawn};
use nit_core::config::{Candidate, Priority, RepoConfig};
use nit_core::names::{AgentName, Branch, IssueId, RepoName, RuleName};

use crate::linear::{Issue, IssueFilter};
use crate::repos::Repo;
use crate::server::procedures::{Caller, Ctx, Procedure};
use crate::state::AppState;
use crate::worktrees::Worktree;

/// What would happen to an issue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// A rule takes it: which one, by name, and for which agent.
    Take {
        rule: RuleName,
        agent: AgentName,
        /// Its worker's PR opens as a draft.
        draft: bool,
    },
    /// Something open blocks it.
    Blocked(Vec<IssueId>),
    /// nit already tracks a worktree for it, on this branch.
    Tracked(Branch),
    /// No rule matches.
    NoRule,
    /// It isn't in an unstarted state, so it is never picked up; a
    /// person may still start it.
    NotUnstarted,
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
    /// Every open issue of `repo` (triage to started), in board order,
    /// and what pickup would do with each: what a person picks from.
    pub async fn board(repo: &RepoName, state: &AppState) -> Self {
        let config = match state.config().await {
            Ok(config) => config,
            Err(e) => return Self::failed(repo, e.to_string()),
        };
        let Some(rules) = config.pickup().repos.get(repo) else {
            return Self::failed(
                repo,
                format!("repos.{repo} in the config names no Linear team: `nit config edit`"),
            );
        };
        match Self::of(repo, rules, &IssueState::OPEN, state).await {
            Ok(issues) => Self {
                repo: repo.clone(),
                error: None,
                issues,
            },
            Err(error) => Self::failed(repo, error),
        }
    }

    fn failed(repo: &RepoName, error: String) -> Self {
        Self {
            repo: repo.clone(),
            error: Some(error),
            issues: Vec::new(),
        }
    }

    /// Look at `repo`: its issues in these `states`, in board
    /// order, and what its `rules` make of each.
    async fn of(
        repo: &RepoName,
        rules: &RepoConfig,
        states: &[IssueState],
        state: &AppState,
    ) -> Result<Vec<Considered>, String> {
        let db = &state.db;
        let said = |e: &dyn std::fmt::Display| e.to_string();
        Repo::named(repo, db).await.map_err(|e| said(&e))?;
        let Some(team) = rules.team.clone() else {
            return Err(format!("repos.{repo} has no Linear `team`"));
        };
        let linear = state.linear_for_repo(repo).await.map_err(|e| said(&e))?;
        let me = linear.viewer().await.map_err(|e| said(&e))?;
        let wanted = IssueFilter {
            projects: rules.project.iter().cloned().collect(),
            states: states.to_vec(),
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
            } else if issue.state != IssueState::Unstarted {
                Decision::NotUnstarted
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
                    Some(taken) => Decision::Take {
                        rule: taken.name.clone(),
                        agent: taken.rule.agent.clone(),
                        draft: taken.rule.draft,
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
            let (issues, error) =
                match Surveyed::of(repo, rules, &[IssueState::Unstarted], state).await {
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
                let Decision::Take { agent, draft, .. } = &considered.decision else {
                    continue;
                };
                let issue = &considered.issue;
                if room == 0 {
                    acted.waiting.push(issue.id.clone());
                    continue;
                }
                match Self::start(&repo.repo, issue, agent, *draft, state).await {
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

    /// Start `agent` on `issue` in `repo`. The spawn moves the issue to
    /// started.
    async fn start(
        repo: &RepoName,
        issue: &Issue,
        agent: &AgentName,
        draft: bool,
        state: &AppState,
    ) -> Result<Started, String> {
        // The same call a person's `nit spawn --issue` makes.
        let spawn = WorkerSpawn {
            repo: repo.to_string(),
            issue: Some(issue.id.to_string()),
            agent: Some(agent.to_string()),
            pr_mode: Some(if draft { PrMode::Draft } else { PrMode::Ready }),
            ..WorkerSpawn::default()
        };
        let spawned = spawn
            .run(&Ctx {
                state,
                caller: Caller::Person,
            })
            .await
            .map_err(|e| e.to_string())?;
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
        })
    }
}
