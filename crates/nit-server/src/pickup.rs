//! Pickup: taking issues on without being asked.
//!
//! A [`Survey`] looks at each project that has rules, reads its
//! unstarted issues from Linear in the order they sit on the board, and
//! decides what would happen to each. A project whose issues are not
//! worked on this machine (it names no repo, or one not registered here)
//! is passed over, and said to be away, not failed. [`Survey::act`] does it: it spawns the
//! issues a rule takes, up to the cap, and queues moving each to started
//! in Linear. [`Survey::pick_up`] does both, one pickup at a time: the
//! [`PickUp`](crate::tasks::PickUp) job calls it, and the scheduler, and
//! filing an issue for a rule, enqueue one.
//!
//! What is eligible is fixed: an issue in a state of the `unstarted`
//! type, with nothing open blocking it, that nit does not already track
//! a worktree for. Rules only say which agent gets it
//! (`nit_core::pickup`).

use uuid::Uuid;

use nit_api::linear::IssueState;
use nit_api::workers::{PrMode, WorkerSpawn};
use nit_core::config::{Candidate, Priority, Project};
use nit_core::names::{AgentName, Branch, IssueId, ProjectName, RepoName, RuleName};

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

/// One project's part of a survey.
#[derive(Debug, Clone)]
pub struct Surveyed {
    pub project: ProjectName,
    /// Where its issues are worked: the repo it names, or its profile's
    /// home. `None` if it only files.
    pub repo: Option<RepoName>,
    /// Why its issues are not worked on this machine, if they aren't.
    pub away: Option<String>,
    /// Why the project could not be looked at, if it couldn't.
    pub error: Option<String>,
    /// In the order Linear has them on the board.
    pub issues: Vec<Considered>,
}

impl Surveyed {
    /// Every open issue of `project` (triage to started), in board
    /// order, and what pickup would do with each: what a person picks
    /// from.
    pub async fn board(project: &Project, state: &AppState) -> Self {
        let away = match Self::away(project, state).await {
            Ok(away) => away,
            Err(error) => return Self::failed(project, None, error),
        };
        match Self::of(project, &IssueState::OPEN, state).await {
            Ok(issues) => Self {
                project: project.name.clone(),
                repo: project.repo.clone(),
                away,
                error: None,
                issues,
            },
            Err(error) => Self::failed(project, away, error),
        }
    }

    fn failed(project: &Project, away: Option<String>, error: String) -> Self {
        Self {
            project: project.name.clone(),
            repo: project.repo.clone(),
            away,
            error: Some(error),
            issues: Vec::new(),
        }
    }

    /// Why `project`'s issues are not worked on this machine, if they
    /// aren't.
    async fn away(project: &Project, state: &AppState) -> Result<Option<String>, String> {
        let Some(repo) = &project.repo else {
            return Ok(Some(
                "it names no repo, so its issues are not worked here".to_string(),
            ));
        };
        let found = Repo::find_by_name(repo, &state.db)
            .await
            .map_err(|e| e.to_string())?;
        Ok(found.is_none().then(|| match project.home() {
            Some(_) => format!("its profile's home, `{repo}`, is not known here (`nit repo ls`)"),
            None => format!("its repo `{repo}` is not on this machine (`nit repo ls`)"),
        }))
    }

    /// Look at `project`: its issues in these `states`, in board order,
    /// and what its rules make of each.
    async fn of(
        project: &Project,
        states: &[IssueState],
        state: &AppState,
    ) -> Result<Vec<Considered>, String> {
        let db = &state.db;
        let said = |e: &dyn std::fmt::Display| e.to_string();
        let linear = state.linear(&project.profile).await.map_err(|e| said(&e))?;
        let me = linear.viewer().await.map_err(|e| said(&e))?;
        let wanted = IssueFilter {
            projects: project.linear_project.iter().cloned().collect(),
            states: states.to_vec(),
            ..IssueFilter::team(project.team.clone())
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
                match project.rule_for(&candidate) {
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

/// An issue a worker was started on, in a repo or a home.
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
    /// The projects that have rules.
    pub projects: Vec<Surveyed>,
}

impl Survey {
    /// Take a survey and act on it. Pickups run one at a time: two that
    /// overlapped would both see an issue as free, and the second's spawn
    /// of it would be refused.
    pub async fn pick_up(state: &AppState) -> Result<Acted, String> {
        let _alone = state.picking_up.lock().await;
        Ok(Self::take(state).await?.act(state).await)
    }

    /// Look at every project that has rules, and whose issues are
    /// worked here. Changes nothing.
    pub async fn take(state: &AppState) -> Result<Self, String> {
        let config = state.config().await.map_err(|e| e.to_string())?;
        let active = Worktree::count_picked_up(&state.db)
            .await
            .map_err(|e| e.to_string())?;
        let mut projects = Vec::new();
        for project in config.projects() {
            if project.pickup.is_empty() {
                continue;
            }
            let surveyed = match Surveyed::away(project, state).await {
                // Passed over: nothing is asked of Linear for it.
                Ok(Some(away)) => Surveyed {
                    project: project.name.clone(),
                    repo: project.repo.clone(),
                    away: Some(away),
                    error: None,
                    issues: Vec::new(),
                },
                Ok(None) => match Surveyed::of(project, &[IssueState::Unstarted], state).await {
                    Ok(issues) => Surveyed {
                        project: project.name.clone(),
                        repo: project.repo.clone(),
                        away: None,
                        error: None,
                        issues,
                    },
                    Err(error) => Surveyed::failed(project, None, error),
                },
                Err(error) => Surveyed::failed(project, None, error),
            };
            projects.push(surveyed);
        }
        Ok(Self {
            max_workers: config.max_workers(),
            active,
            projects,
        })
    }

    /// Start a worker on each issue a rule takes, in order, while there
    /// is room under the cap.
    pub async fn act(self, state: &AppState) -> Acted {
        let mut room = self.max_workers.saturating_sub(self.active);
        let mut acted = Acted::default();
        for project in &self.projects {
            // Its issues are not worked here.
            let (Some(repo), None) = (&project.repo, &project.away) else {
                continue;
            };
            for considered in &project.issues {
                let Decision::Take { agent, draft, .. } = &considered.decision else {
                    continue;
                };
                let issue = &considered.issue;
                // Two projects' issues may overlap (one of them the whole
                // team's): the first to take an issue has it.
                if acted.started.iter().any(|s| s.issue == issue.id) {
                    continue;
                }
                // A person may have started it since the survey.
                match Worktree::find_by_issue(&issue.id, &state.db).await {
                    Ok(None) => {}
                    Ok(Some(_)) => continue,
                    Err(e) => {
                        acted.failed.push(format!("{}: {e}", issue.id));
                        continue;
                    }
                }
                if room == 0 {
                    acted.waiting.push(issue.id.clone());
                    continue;
                }
                match Self::start(repo, issue, agent, *draft, state).await {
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

    /// Start `agent` on `issue` in `repo` (or a home). The spawn moves the issue to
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
