//! Pickup: taking issues on without being asked.
//!
//! A [`survey`] looks at each repo that has rules, reads its unstarted
//! issues from Linear in the order they sit on the board, and decides
//! what would happen to each. A [`run`] acts on a survey: it spawns the
//! issues that a rule takes, up to the cap, and moves each to started in
//! Linear. [`PickupService`] runs one on a timer.
//!
//! What is eligible is fixed: an issue in a state of the `unstarted`
//! kind, with nothing open blocking it, that nit does not already track
//! a worktree for. Rules only say which agent gets it
//! (`nit_core::pickup`).

use std::time::Duration;

use tokio::sync::watch;
use tokio::task::spawn_blocking;

use nit_api::workers::WorkerSpawn;
use nit_core::pickup::{Candidate, Pickup, Priority};
use nit_core::Agents;

use crate::auth::Caller;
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
    Take { rule: usize, agent: String },
    /// Something open blocks it.
    Blocked(Vec<String>),
    /// nit already tracks a worktree for it, on this branch.
    Tracked(String),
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
    pub repo: String,
    /// Why the repo could not be looked at, if it couldn't.
    pub error: Option<String>,
    /// In the order Linear has them on the board.
    pub issues: Vec<Considered>,
}

/// What pickup sees, and how much room it has.
#[derive(Debug, Clone)]
pub struct Survey {
    pub max_workers: u32,
    /// Picked-up workers that are starting or running now.
    pub active: u32,
    pub repos: Vec<Surveyed>,
}

/// An issue a run started a worker on.
#[derive(Debug, Clone)]
pub struct Started {
    pub repo: String,
    pub issue: String,
    pub branch: String,
    pub agent: String,
    /// What went wrong moving it in Linear, if that did. The worker is
    /// running either way.
    pub not_moved: Option<String>,
}

/// What a run did.
#[derive(Debug, Clone)]
pub struct Ran {
    pub started: Vec<Started>,
    /// Issues a rule takes that there was no room for.
    pub waiting: Vec<String>,
    /// Spawns that were refused, as `issue: why`.
    pub failed: Vec<String>,
}

/// The machine's config, as it is on disk now.
async fn config(state: &AppState) -> Result<Agents, String> {
    let path = state.place.config_file.clone();
    spawn_blocking(move || Agents::load_from(&path))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

async fn survey_repo(
    state: &AppState,
    name: &str,
    pickup: &Pickup,
) -> Result<Vec<Considered>, String> {
    let rules = &pickup.repos[name];
    let db = &state.db;
    Repo::find(db, name).await.map_err(|e| e.to_string())?;
    let team = rules.team.clone().unwrap_or_default();
    let linear = Connection::pick(db, rules.linear.as_deref())
        .await
        .map_err(|e| e.to_string())?
        .client(&state.place.linear_url);
    let me = linear.viewer().await.map_err(|e| e.to_string())?;
    let mut issues = linear
        .issues(&IssueFilter {
            team,
            projects: rules.project.iter().cloned().collect(),
            state_types: vec![ELIGIBLE.to_string()],
            ..IssueFilter::default()
        })
        .await
        .map_err(|e| e.to_string())?;
    issues.sort_by(|a, b| a.sort_order.total_cmp(&b.sort_order));

    let mut considered = Vec::new();
    for issue in issues {
        let tracked = Worktree::find_by_issue(db, &issue.identifier)
            .await
            .map_err(|e| e.to_string())?;
        let decision = if let Some(worktree) = tracked {
            Decision::Tracked(worktree.branch().to_string())
        } else if issue.is_blocked() {
            let open = issue.blocked_by.iter().filter(|b| !b.done);
            Decision::Blocked(open.map(|b| b.identifier.clone()).collect())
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

/// Look at every repo that has rules. Changes nothing.
pub async fn survey(state: &AppState) -> Result<Survey, String> {
    let config = config(state).await?;
    let pickup = config.pickup();
    let active = Worktree::picked_up_active(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    let mut repos = Vec::new();
    for (name, rules) in &pickup.repos {
        if rules.pickup.is_empty() {
            continue;
        }
        let (issues, error) = match survey_repo(state, name, pickup).await {
            Ok(issues) => (issues, None),
            Err(error) => (Vec::new(), Some(error)),
        };
        repos.push(Surveyed {
            repo: name.clone(),
            error,
            issues,
        });
    }
    Ok(Survey {
        max_workers: pickup.max_workers,
        active,
        repos,
    })
}

/// Survey, then start a worker on each issue a rule takes, in order,
/// while there is room under the cap.
pub async fn run(state: &AppState) -> Result<Ran, String> {
    let survey = survey(state).await?;
    let mut room = survey.max_workers.saturating_sub(survey.active);
    let mut ran = Ran {
        started: Vec::new(),
        waiting: Vec::new(),
        failed: Vec::new(),
    };
    let owner = Caller::Owner;
    let ctx = Ctx {
        caller: &owner,
        state,
    };
    for repo in &survey.repos {
        for considered in &repo.issues {
            let Decision::Take { agent, .. } = &considered.decision else {
                continue;
            };
            let issue = &considered.issue;
            if room == 0 {
                ran.waiting.push(issue.identifier.clone());
                continue;
            }
            // The same call a person's `nit spawn --issue` makes.
            let spawn = WorkerSpawn {
                repo: repo.repo.clone(),
                issue: Some(issue.identifier.clone()),
                agent: Some(agent.clone()),
                ..WorkerSpawn::default()
            };
            let spawned = match spawn.run(&ctx).await {
                Ok(spawned) => spawned,
                Err(e) => {
                    ran.failed.push(format!("{}: {e}", issue.identifier));
                    continue;
                }
            };
            room -= 1;
            if let Err(e) = Worktree::mark_picked_up(&state.db, &spawned.id).await {
                tracing::warn!("could not record {} as picked up: {e}", issue.identifier);
            }
            // Moved once a worker is on it, so an issue is never left
            // started with nobody working it.
            let not_moved = move_to_started(state, &repo.repo, issue).await.err();
            ran.started.push(Started {
                repo: repo.repo.clone(),
                issue: issue.identifier.clone(),
                branch: spawned.branch,
                agent: agent.clone(),
                not_moved,
            });
        }
    }
    Ok(ran)
}

async fn move_to_started(state: &AppState, repo: &str, issue: &Issue) -> Result<(), String> {
    let config = config(state).await?;
    let linear = config
        .pickup()
        .repos
        .get(repo)
        .and_then(|r| r.linear.clone());
    Connection::pick(&state.db, linear.as_deref())
        .await
        .map_err(|e| e.to_string())?
        .client(&state.place.linear_url)
        .start(issue)
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Runs pickup on a timer, for as long as the daemon runs.
pub struct PickupService;

#[async_trait::async_trait]
impl Service for PickupService {
    type State = AppState;

    const NAME: &'static str = "pickup";

    async fn run(state: AppState, mut shutdown_rx: watch::Receiver<()>) {
        let every = Duration::from_secs(state.place.pickup_interval_secs.max(1));
        loop {
            tokio::select! {
                _ = shutdown_rx.changed() => return,
                _ = tokio::time::sleep(every) => {}
            }
            // With no rules there is nothing to ask Linear.
            match config(&state).await {
                Ok(config) if !config.pickup().is_on() => continue,
                Ok(_) => {}
                Err(e) => {
                    tracing::warn!("pickup: {e}");
                    continue;
                }
            }
            match run(&state).await {
                Ok(ran) => {
                    for started in &ran.started {
                        tracing::info!(
                            "pickup: {} -> {} in {} on {}",
                            started.issue,
                            started.agent,
                            started.repo,
                            started.branch
                        );
                        if let Some(why) = &started.not_moved {
                            tracing::warn!(
                                "pickup: {} was not moved in Linear: {why}",
                                started.issue
                            );
                        }
                    }
                    for failed in &ran.failed {
                        tracing::warn!("pickup: {failed}");
                    }
                }
                Err(e) => tracing::warn!("pickup: {e}"),
            }
        }
    }
}
