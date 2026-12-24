//! Linear procedures: the issues nit reads, and the documents they link
//! to, each with the key of the Linear profile it is in.

pub mod issue_get;
pub mod issue_ls;
pub mod issue_new;
pub mod issue_set;

use nit_api::linear::{BlockerInfo, DocumentInfo, IssueInfo, IssuePriority};
use nit_core::config::{Config, Priority, Profile, Project};
use nit_core::names::{IssueId, ProfileName, ProjectName, RepoName, TeamKey};

use super::{Caller, Ctx, ProcedureError};
use crate::linear::client::LinearError;
use crate::linear::{Document, Issue, Linear, ProfileError};
use crate::worktrees::Worktree;

impl From<ProfileError> for ProcedureError {
    fn from(e: ProfileError) -> Self {
        ProcedureError::failed(e)
    }
}

impl From<LinearError> for ProcedureError {
    fn from(e: LinearError) -> Self {
        ProcedureError::Failed(format!("Linear: {e}"))
    }
}

/// The project a call means: the one it names, else the one project of
/// the repo it names. Refused if it names neither, or a repo with no
/// project or several, or a project and a repo that isn't its.
pub fn project_of<'a>(
    config: &'a Config,
    project: Option<&str>,
    repo: Option<&str>,
) -> Result<&'a Project, ProcedureError> {
    let repo = repo.map(RepoName::parse).transpose()?;
    let found = match (project, &repo) {
        (Some(name), _) => config.project(&ProjectName::parse(name)?),
        (None, Some(repo)) => config.project_in(repo),
        (None, None) => {
            return Err(ProcedureError::InvalidParams(
                "give `project`, or a `repo` to take it from".to_string(),
            ))
        }
    }
    .map_err(ProcedureError::failed)?;
    if let Some(repo) = repo.filter(|repo| found.repo.as_ref() != Some(repo)) {
        return Err(ProcedureError::InvalidParams(format!(
            "the project `{}` is not worked in the repo `{repo}`: give one or the other",
            found.name
        )));
    }
    Ok(found)
}

/// NOTE(canonical): where a worker's issue calls keep to. A worker
/// files in the project it was spawned for unless it names another, and
/// never reaches a project, issue or team of another Linear profile. It
/// guards against mistakes; it is not a boundary (a worker says who it
/// is, and its shell can reach the socket). A worker on a task in a
/// profile's home keeps to that profile, whether or not a project is
/// worked there. A person, an agent nit didn't start, a worker whose
/// repo is in no project, and a standing worker (which speaks for its
/// person, on anything) have none.
pub struct Lane {
    /// The profile of the worker's project.
    profile: Profile,
    /// The worker's projects, in that profile: the one it was spawned
    /// for, or those it may have been, where its repo has several.
    projects: Vec<ProjectName>,
}

impl Lane {
    /// The caller's lane, if it is a worker whose repo is in a project, or
    /// one on a task in a home: its repo's projects, those in its issue's team first where it has
    /// one. Where they are in more than one profile, it has none.
    pub async fn of(ctx: &Ctx<'_>, config: &Config) -> Result<Option<Self>, ProcedureError> {
        let Caller::Agent(Some(worker)) = ctx.caller else {
            return Ok(None);
        };
        let Some(worktree) = Worktree::find_by_id(worker, &ctx.state.db).await? else {
            return Ok(None);
        };
        if worktree.standing_for().is_some() {
            return Ok(None);
        }
        let mut projects = config.projects_in(worktree.repo());
        if let Some(issue) = worktree.issue() {
            let in_team: Vec<&Project> = projects
                .iter()
                .copied()
                .filter(|p| &p.team == issue.team())
                .collect();
            if !in_team.is_empty() {
                projects = in_team;
            }
        }
        let Some(first) = projects.first() else {
            let home = config.home_at(worktree.repo());
            return Ok(home.map(|profile| Self {
                profile: profile.clone(),
                projects: Vec::new(),
            }));
        };
        if projects.iter().any(|p| p.profile != first.profile) {
            return Ok(None);
        }
        Ok(Some(Self {
            profile: first.profile.clone(),
            projects: projects.iter().map(|p| p.name.clone()).collect(),
        }))
    }

    /// The project the worker files in when it names none.
    fn own<'a>(&self, config: &'a Config) -> Result<&'a Project, ProcedureError> {
        match self.projects.as_slice() {
            [one] => config.project(one).map_err(ProcedureError::failed),
            [] => Err(ProcedureError::InvalidParams(format!(
                "no project is worked in the home of the profile {}, where this worker is: name \
                 one of the profile's with `project`",
                self.profile
            ))),
            several => Err(ProcedureError::InvalidParams(format!(
                "this worker's repo is in more than one project ({}): name one with `project`",
                several
                    .iter()
                    .map(|p| format!("`{p}`"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))),
        }
    }

    /// Refused unless `profile`, which `what` is in, is the worker's.
    fn keeps(&self, profile: &Profile, what: &str) -> Result<(), ProcedureError> {
        if profile == &self.profile {
            return Ok(());
        }
        Err(ProcedureError::Failed(format!(
            "{what} is in the Linear profile {profile}, and this worker is in the profile {}: \
             it keeps to its own, so nothing was done",
            self.profile
        )))
    }

    /// The profile a team of `team` is reached in, by the worker: its
    /// own, if `named` is too, and the config places the team in no other
    /// profile, and its workspace has the team.
    async fn profile_for_team(
        &self,
        team: &TeamKey,
        named: Option<&ProfileName>,
        config: &Config,
        ctx: &Ctx<'_>,
    ) -> Result<&Profile, ProcedureError> {
        let what = format!("the team {team}");
        if let Some(name) = named {
            let profile = config.profile(name).map_err(ProcedureError::failed)?;
            self.keeps(profile, &format!("{what} named"))?;
        }
        if config.profiles().len() == 1 {
            return Ok(&self.profile);
        }
        let placed = config.profiles_with_team(team);
        if placed.contains(&&self.profile) {
            return Ok(&self.profile);
        }
        if let Some(other) = placed.first() {
            self.keeps(other, &what)?;
        }
        let has = ctx
            .state
            .linear(&self.profile)
            .await?
            .has_team(team)
            .await?;
        match has {
            true => Ok(&self.profile),
            false => Err(ProcedureError::Failed(format!(
                "this worker is in the Linear profile {}, which has no team {team}: \
             it keeps to its own profile, so nothing was done",
                self.profile
            ))),
        }
    }
}

/// The project a call means, as [`project_of`] finds it; for a worker,
/// its own where it names none, and refused if it is of another profile.
pub fn project_for<'a>(
    config: &'a Config,
    lane: Option<&Lane>,
    project: Option<&str>,
    repo: Option<&str>,
) -> Result<&'a Project, ProcedureError> {
    let Some(lane) = lane else {
        return project_of(config, project, repo);
    };
    if project.is_none() && repo.is_none() {
        return lane.own(config);
    }
    let found = project_of(config, project, repo)?;
    lane.keeps(&found.profile, &format!("the project `{}`", found.name))?;
    Ok(found)
}

/// Linear for an issue or a team of `team`, the profile `named` if it
/// names one, or that of a worktree in `repo`: as the state finds it for
/// any caller, and for a worker, only in its own profile.
pub async fn linear_for(
    ctx: &Ctx<'_>,
    team: &TeamKey,
    named: Option<&ProfileName>,
    repo: Option<&RepoName>,
) -> Result<Linear, ProcedureError> {
    let config = ctx.state.config().await.map_err(ProcedureError::failed)?;
    if let Some(lane) = Lane::of(ctx, &config).await? {
        let profile = lane.profile_for_team(team, named, &config, ctx).await?;
        return Ok(ctx.state.linear(profile).await?);
    }
    Ok(match (repo, named) {
        (Some(repo), None) => ctx.state.linear_in_repo(repo, team).await?,
        _ => ctx.state.linear_for_team(team, named).await?,
    })
}

/// An issue as it was found, with the documents it links to.
pub struct Found;

impl Found {
    /// The issue `id` names in `linear`, and its documents.
    pub async fn find(
        linear: &Linear,
        id: &IssueId,
    ) -> Result<(Issue, Vec<Document>), ProcedureError> {
        let Some(issue) = linear.issue(id).await? else {
            return Err(ProcedureError::Failed(format!("no issue `{id}` in Linear")));
        };
        let documents = linear.documents(&issue.documents).await?;
        Ok((issue, documents))
    }

    /// What was found, as the wire gives it.
    pub fn info(issue: Issue, documents: Vec<Document>) -> IssueInfo {
        IssueInfo {
            identifier: issue.id.to_string(),
            title: issue.title,
            description: issue.description,
            url: issue.url,
            branch_name: issue.branch_name,
            state: issue.state,
            priority: issue.priority,
            team: issue.team.to_string(),
            project: issue.project,
            assignee: issue.assignee.map(|person| person.name),
            parent: issue.parent,
            labels: issue.labels,
            blocked_by: issue
                .blocked_by
                .into_iter()
                .map(|blocker| BlockerInfo {
                    identifier: blocker.id.to_string(),
                    done: blocker.done,
                })
                .collect(),
            documents: documents
                .into_iter()
                .map(|document| DocumentInfo {
                    title: document.title,
                    url: document.url,
                    content: document.content,
                })
                .collect(),
        }
    }
}

/// The config's word for a priority off the wire.
fn from_wire(priority: IssuePriority) -> Priority {
    match priority {
        IssuePriority::None => Priority::None,
        IssuePriority::Low => Priority::Low,
        IssuePriority::Medium => Priority::Medium,
        IssuePriority::High => Priority::High,
        IssuePriority::Urgent => Priority::Urgent,
    }
}

/// The ids `named` names, each once; one that isn't an id is refused,
/// naming it, as `field`.
fn issue_ids(field: &str, named: &[String]) -> Result<Vec<IssueId>, ProcedureError> {
    let mut ids: Vec<IssueId> = Vec::new();
    for name in named {
        let id = IssueId::parse(name.trim())
            .map_err(|e| ProcedureError::InvalidParams(format!("{field}: {e}")))?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// The issues `named` names, as Linear has them, to block `of` (an
/// issue not filed yet, if `None`): one that isn't an issue Linear has,
/// or is `of` itself, is refused, naming it, as `field`.
async fn blockers(
    field: &str,
    named: &[String],
    of: Option<&IssueId>,
    linear: &Linear,
) -> Result<Vec<Issue>, ProcedureError> {
    let ids = issue_ids(field, named)?;
    if let Some(of) = of.filter(|of| ids.contains(of)) {
        return Err(ProcedureError::InvalidParams(format!(
            "{field}: {of} can't block itself"
        )));
    }
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for id in ids {
        match linear.issue(&id).await? {
            Some(issue) => found.push(issue),
            None => missing.push(format!("`{id}`")),
        }
    }
    if !missing.is_empty() {
        return Err(ProcedureError::Failed(format!(
            "{field}: no issue {} in Linear",
            missing.join(", ")
        )));
    }
    Ok(found)
}
