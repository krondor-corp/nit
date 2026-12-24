//! [`Project`] — where issues are in Linear, apart from where the checkout
//! is: a profile, a team, a Linear project, and the rules pickup takes
//! its issues by. It may name the repo they are worked in, or say they
//! are worked in its profile's home.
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
//!
//! [projects.job-search]
//! profile = "krondor"
//! linear_project = "job-search"
//! home = true                       # worked in the profile's home, in place of a repo
//! ```
//!
//! A project's `pickup` replaces its profile's whole: the two are never
//! merged. Several projects may name one repo. A project with no repo, or
//! whose repo is not registered here, files and changes issues, but is
//! never spawned for. One with `home = true` belongs to no repo: its
//! workers sit in its profile's home, with no branch, worktree or PR.
//!
//! A profile that says its repos itself has no `[projects]` entries: each
//! repo under its `spawn` is a project of the repo's name, with the
//! profile's own rules (see `profile`). An entry there with `home = true`
//! is a project of the entry's name, worked in the profile's home.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::pickup::{attach, narrowed, Attached, Candidate, Rule};
use super::profile::{Home, Profile, ProfileEntry};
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
    /// Its issues are worked in its profile's home, and no repo.
    #[serde(default)]
    home: bool,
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
    /// Where its issues are worked, by the name nit knows the place by:
    /// a repo, or its profile's home ([`Project::home`]).
    pub repo: Option<RepoName>,
    /// Tried in order; the first that matches takes the issue.
    pub pickup: Vec<Attached>,
}

impl Project {
    /// Its profile's home, if that is where its issues are worked, and
    /// not a repo.
    pub fn home(&self) -> Option<&Home> {
        self.profile
            .home()
            .filter(|home| self.repo.as_ref() == Some(home.place()))
    }

    /// The rule it has by this name.
    pub fn rule(&self, name: &RuleName) -> Option<&Attached> {
        self.pickup.iter().find(|a| &a.name == name)
    }

    /// The first rule that takes `issue`.
    pub fn rule_for(&self, issue: &Candidate<'_>) -> Option<&Attached> {
        self.pickup.iter().find(|a| a.rule.matches(issue))
    }
}

/// A repo a profile spawns in, or work it does in its home, as the file
/// has it under `[profiles.<name>.spawn]`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub(super) struct SpawnEntry {
    linear_project: Option<String>,
    team: Option<TeamKey>,
    /// It is no repo: its issues are worked in the profile's home, and
    /// the entry's name is only the project's.
    home: bool,
    /// Only these of its profile's rules; left out, all of them.
    rules: Option<Vec<RuleName>>,
}

impl SpawnEntry {
    /// The project it is: one of `repo`'s name, in `profile`, with the
    /// profile's `own` rules or the ones of them it lists. `is_repo` is
    /// whether the config has a repo of a name. Why not, if it can't be.
    pub fn check(
        &self,
        repo: &RepoName,
        profile: &Profile,
        own: &[Attached],
        is_repo: &dyn Fn(&RepoName) -> bool,
    ) -> Result<Project, String> {
        let at = format!("profiles.{}.spawn.{repo}", profile.name());
        if self.home && is_repo(repo) {
            return Err(format!(
                "{at}: `home` says it is worked in the profile's home, and there is a repo \
                 `{repo}`: give it a name that is no repo's, or take `home` out"
            ));
        }
        let place = match self.home {
            true => housed(&at, profile)?,
            false => repo.clone(),
        };
        let pickup = match &self.rules {
            Some(names) => narrowed(names, own).map_err(|why| format!("{at}.rules: {why}"))?,
            None => own.to_vec(),
        };
        let team = self
            .team
            .clone()
            .or_else(|| profile.team().cloned())
            .ok_or_else(|| format!("{at}: there is no Linear `team`: set one, or the profile's"))?;
        Ok(Project {
            name: ProjectName::of_repo(repo),
            profile: profile.clone(),
            team,
            linear_project: self.linear_project.clone(),
            repo: Some(place),
            pickup,
        })
    }
}

/// The place work in `profile`'s home is done, by the name nit knows it
/// by. Refused, for the entry `at`, if the profile has no home.
fn housed(at: &str, profile: &Profile) -> Result<RepoName, String> {
    let home = profile.home().ok_or_else(|| {
        format!(
            "{at}: `home` says its issues are worked in its profile's home, and the profile \
             {profile} has none: give it a `home`"
        )
    })?;
    Ok(home.place().clone())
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
        if entries.get(profile.name()).is_some_and(ProfileEntry::owns) {
            return Err(format!(
                "{at}: the profile `{name}` says its rules and repos itself (`rules`, `spawn`): \
                 write this one under [profiles.{name}.spawn], by its repo's name",
                name = profile.name()
            ));
        }
        let repo = match (self.home, self.repo) {
            (true, Some(repo)) => {
                return Err(format!(
                    "{at}: its issues are worked in the repo `{repo}` or in its profile's home, \
                     not both: take out `repo` or `home`"
                ))
            }
            (true, None) => Some(housed(&at, profile)?),
            (false, repo) => repo,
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
            repo,
            pickup,
        })
    }
}
