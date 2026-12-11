//! [`Project`] — where issues are in Linear, apart from where the checkout
//! is: a profile, a team, a Linear project, and the rules pickup takes
//! its issues by. It may name the repo they are worked in.
//!
//! ```toml
//! [profiles.krondor]
//! key_file = "~/.config/nit/linear-krondor"
//! team = "KRO"
//! pickup = ["opus", "bot"]          # every project in this profile
//!
//! [projects.nit]
//! profile = "krondor"               # the only profile, if left out
//! linear_project = "nit"
//! team = "KRO"                      # the profile's, if left out
//! repo = "nit"                      # a repo nit knows; none, and it only files
//! pickup = ["bot"]                  # its own list, instead of the profile's
//! ```
//!
//! A project's `pickup` replaces its profile's whole: the two are never
//! merged. Several projects may name one repo. A project with no repo, or
//! whose repo is not registered here, files and changes issues, but is
//! never spawned for.
//!
//! `[repos.<name>]` with `profile`, `team`, `project` or `pickup` is read
//! as a project of the repo's name, as it was before there were projects.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::pickup::{attach, Attach, Attached, Candidate, Rule};
use super::profile::{Profile, ProfileEntry};
use super::repo::RepoEntry;
use crate::names::{AgentName, ProfileName, ProjectName, RepoName, RuleName, TeamKey};

/// A project as the file has it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProjectEntry {
    #[serde(default)]
    profile: Option<ProfileName>,
    linear_project: String,
    #[serde(default)]
    team: Option<TeamKey>,
    #[serde(default)]
    repo: Option<RepoName>,
    #[serde(default)]
    pickup: Option<Vec<RuleName>>,
}

/// Where issues are in Linear, and the rules pickup takes them by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Project {
    pub name: ProjectName,
    /// The Linear workspace, and so the key, its issues are read with.
    pub profile: Profile,
    /// Its team: its own, else its profile's.
    pub team: TeamKey,
    /// Only this Linear project's issues; a repo's own settings may leave
    /// it out, for the whole team.
    pub linear_project: Option<String>,
    /// The repo its issues are worked in, by the name nit knows it by.
    pub repo: Option<RepoName>,
    /// Tried in order; the first that matches takes the issue.
    pub pickup: Vec<Attached>,
}

impl Project {
    /// The rule it has by this name.
    pub fn rule(&self, name: &RuleName) -> Option<&Attached> {
        self.pickup.iter().find(|a| &a.name == name)
    }

    /// The first rule that takes `issue`.
    pub fn rule_for(&self, issue: &Candidate<'_>) -> Option<&Attached> {
        self.pickup.iter().find(|a| a.rule.matches(issue))
    }
}

/// A project before it is checked, from either place it may be written.
pub(super) struct Draft {
    name: ProjectName,
    /// Where it is written: `projects.nit`, or `repos.nit`.
    at: String,
    /// Written as a repo's own settings.
    in_repo: bool,
    profile: Option<ProfileName>,
    team: Option<TeamKey>,
    linear_project: Option<String>,
    repo: Option<RepoName>,
    pickup: Option<Vec<Attach>>,
}

impl Draft {
    pub fn of_project(name: ProjectName, entry: ProjectEntry) -> Self {
        Self {
            at: format!("projects.{name}"),
            name,
            in_repo: false,
            profile: entry.profile,
            team: entry.team,
            linear_project: Some(entry.linear_project),
            repo: entry.repo,
            pickup: entry
                .pickup
                .map(|names| names.into_iter().map(Attach::Named).collect()),
        }
    }

    /// A repo's own Linear settings, if it has any.
    pub fn of_repo(repo: &RepoName, entry: &mut RepoEntry) -> Option<Self> {
        entry.is_in_linear().then(|| Self {
            name: ProjectName::of_repo(repo),
            at: format!("repos.{repo}"),
            in_repo: true,
            profile: entry.profile.take(),
            team: entry.team.take(),
            linear_project: entry.project.take(),
            repo: Some(repo.clone()),
            pickup: entry.pickup.take(),
        })
    }

    pub fn name(&self) -> &ProjectName {
        &self.name
    }

    /// The project it is: its profile found, its team and rules
    /// defaulted from the profile's, every rule found. `None` for a
    /// repo's settings that name a profile and nothing it places in
    /// Linear. Why not, if it can't be.
    pub fn check(
        self,
        profiles: &[Profile],
        entries: &BTreeMap<ProfileName, ProfileEntry>,
        rules: &BTreeMap<RuleName, Rule>,
        is_agent: &dyn Fn(&AgentName) -> bool,
    ) -> Result<Option<Project>, String> {
        let at = &self.at;
        let profile = match &self.profile {
            Some(name) if entries.is_empty() => {
                return Err(format!(
                    "{at}: `profile = \"{name}\"` names a Linear profile, and none is defined: \
                     add [profiles.{name}], or leave it out"
                ))
            }
            Some(name) => profiles
                .iter()
                .find(|p| p.name() == Some(name))
                .ok_or_else(|| format!("{at}: there is no profile `{name}`"))?,
            None => match profiles {
                [only] => only,
                _ => {
                    return Err(format!(
                        "{at}: there is more than one Linear profile: say which with `profile`"
                    ))
                }
            },
        };
        let pickup = match self.pickup {
            Some(own) => own,
            None => profile
                .name()
                .and_then(|name| entries.get(name))
                .map(|entry| entry.pickup.iter().cloned().map(Attach::Named).collect())
                .unwrap_or_default(),
        };
        let pickup = attach(pickup, rules).map_err(|why| format!("{at}.pickup: {why}"))?;
        for attached in &pickup {
            if !is_agent(&attached.rule.agent) {
                return Err(format!(
                    "{at}.pickup, rule {}: there is no agent `{}`",
                    attached.name, attached.rule.agent
                ));
            }
        }
        let Some(team) = self.team.or_else(|| profile.team().cloned()) else {
            return match (self.in_repo, &self.linear_project, pickup.is_empty()) {
                (false, _, _) => Err(format!(
                    "{at}: there is no Linear `team`: set one, or the profile's"
                )),
                (true, Some(_), _) => {
                    Err(format!("{at}: `project` needs the Linear `team` it is in"))
                }
                (true, None, false) => {
                    Err(format!("{at}: rules need the Linear `team` to look in"))
                }
                // Only its profile: nothing in Linear to find yet.
                (true, None, true) => Ok(None),
            };
        };
        Ok(Some(Project {
            name: self.name,
            profile: profile.clone(),
            team,
            linear_project: self.linear_project,
            repo: self.repo,
            pickup,
        }))
    }
}
