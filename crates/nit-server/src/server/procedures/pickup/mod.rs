//! Pickup procedures: what pickup would do with each issue. Picking up
//! itself is the daemon's, on its timer (`crate::pickup`).

pub mod ls;

use nit_api::pickup::{PickupIssue, PickupProject, RuleInfo};
use nit_core::config::Project;

use crate::pickup::Surveyed;

/// A project's pickup rules, in brief, in the order they are tried.
pub fn rule_infos(project: &Project) -> Vec<RuleInfo> {
    project
        .pickup
        .iter()
        .map(|attached| RuleInfo {
            rule: attached.name.to_string(),
            agent: attached.rule.agent.to_string(),
            draft: attached.rule.draft,
            says: attached.rule.says(),
            alternatives: attached.rule.any.len(),
        })
        .collect()
}

/// What a survey made of a project, as the wire gives it, with the
/// project's rules.
pub fn board(surveyed: Surveyed, project: Option<&Project>) -> PickupProject {
    PickupProject {
        project: surveyed.project.to_string(),
        repo: surveyed.repo.map(|repo| repo.to_string()),
        away: surveyed.away,
        error: surveyed.error,
        issues: surveyed.issues.into_iter().map(PickupIssue::from).collect(),
        rules: project.map(rule_infos).unwrap_or_default(),
        states: Vec::new(),
    }
}
