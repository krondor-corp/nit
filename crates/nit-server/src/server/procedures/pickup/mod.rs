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
        .enumerate()
        .map(|(at, rule)| RuleInfo {
            rule: at + 1,
            agent: rule.agent.to_string(),
            draft: rule.draft,
            says: rule.says(),
            alternatives: rule.any.len(),
        })
        .collect()
}
