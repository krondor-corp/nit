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
//! linear_project = "nit"           # left out: every issue of the team
//! team = "KRO"                      # the profile's, if left out
//! repo = "nit"                      # a repo nit knows; none, and it only files
//! pickup = ["bot"]                  # its own list, instead of the profile's
//! ```
//!
//! A project's `pickup` replaces its profile's whole: the two are never
//! merged. Several projects may name one repo. A project with no repo, or
//! whose repo is not registered here, files and changes issues, but is
//! never spawned for.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::pickup::{attach, Attached, Candidate, Rule};
use super::profile::{Profile, ProfileEntry};
use crate::names::{AgentName, ProfileName, ProjectName, RepoName, RuleName, TeamKey};

/// A project as the file has it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ProjectEntry {
    #[serde(default)]
    profile: Option<ProfileName>,
    #[serde(default)]
    linear_project: Option<String>,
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
    /// Only this Linear project's issues; left out, the whole team's.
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

impl ProjectEntry {
    /// The project `name` it is: its profile found, its team and rules
    /// defaulted from the profile's, every rule found. Why not, if it
    /// can't be.
    pub fn check(
        self,
        name: ProjectName,
        profiles: &[Profile],
        entries: &BTreeMap<ProfileName, ProfileEntry>,
        rules: &BTreeMap<RuleName, Rule>,
        is_agent: &dyn Fn(&AgentName) -> bool,
    ) -> Result<Project, String> {
        let at = format!("projects.{name}");
        let profile = match (&self.profile, profiles) {
            (_, []) => {
                return Err(format!(
                    "{at}: there is no Linear profile to find its issues with: add one, \
                     [profiles.<name>] with the `key_file` that holds its Linear key"
                ))
            }
            (Some(wanted), _) => profiles
                .iter()
                .find(|p| p.name() == wanted)
                .ok_or_else(|| format!("{at}: there is no profile `{wanted}`"))?,
            (None, [only]) => only,
            (None, _) => {
                return Err(format!(
                    "{at}: there is more than one Linear profile: say which with `profile`"
                ))
            }
        };
        let pickup = match &self.pickup {
            Some(own) => own.as_slice(),
            None => entries
                .get(profile.name())
                .map(|entry| entry.pickup.as_slice())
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
        let team = self
            .team
            .or_else(|| profile.team().cloned())
            .ok_or_else(|| format!("{at}: there is no Linear `team`: set one, or the profile's"))?;
        Ok(Project {
            name,
            profile: profile.clone(),
            team,
            linear_project: self.linear_project,
            repo: self.repo,
            pickup,
        })
    }
}
