//! Pickup procedures: what pickup would do with each issue. Picking up
//! itself is the daemon's, on its timer (`crate::pickup`).

pub mod ls;

use nit_api::pickup::RuleInfo;
use nit_core::config::RepoConfig;

/// A repo's pickup rules, in brief, in the order they are tried.
pub fn rule_infos(repo: Option<&RepoConfig>) -> Vec<RuleInfo> {
    let Some(repo) = repo else {
        return Vec::new();
    };
    repo.pickup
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
