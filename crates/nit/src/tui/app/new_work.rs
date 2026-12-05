//! [`NewWork`] — new work in the repo the TUI is on: a task you write, a
//! new Linear issue (for one of the repo's pickup rules, or none), or one
//! of its issues.

use nit_api::pickup::{PickupDecision, PickupIssue, PickupRepo};

/// A line of the new-work screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick<'a> {
    /// A task you write: a branch, then a prompt.
    Task,
    /// A new issue you write, filed for the rule chosen.
    NewIssue,
    Issue(&'a PickupIssue),
}

pub struct NewWork {
    pub repo: String,
    /// The repo's open issues, and what pickup would do with each.
    pub board: PickupRepo,
    /// The cursor: 0 is the task, 1 a new issue, then the issues.
    pub at: usize,
    /// Every agent there is, by name, to choose from.
    pub agents: Vec<String>,
    /// The agent chosen, if one was: else the repo's, or the rule's.
    pub agent: Option<String>,
    /// The branch being typed for a task, once it is asked for.
    pub branch: Option<String>,
    /// Whether what it starts opens its PR as a draft, heard only while
    /// a draft (else ready for review).
    pub draft: bool,
    /// The rule a new issue is filed for, counting from 1; none for one
    /// no rule is asked to take.
    pub rule: Option<usize>,
}

impl NewWork {
    pub fn new(repo: String, board: PickupRepo, agents: Vec<String>) -> Self {
        Self {
            repo,
            board,
            at: 0,
            agents,
            agent: None,
            branch: None,
            draft: false,
            rule: None,
        }
    }

    pub fn picks(&self) -> Vec<Pick<'_>> {
        let issues = self.board.issues.iter().map(Pick::Issue);
        [Pick::Task, Pick::NewIssue]
            .into_iter()
            .chain(issues)
            .collect()
    }

    pub fn pick(&self) -> Pick<'_> {
        self.picks()
            .swap_remove(self.at.min(self.board.issues.len() + 1))
    }

    pub fn move_by(&mut self, rows: isize) {
        self.at = self
            .at
            .saturating_add_signed(rows)
            .min(self.board.issues.len() + 1);
    }

    /// The next rule for a new issue: none, then each in turn.
    pub fn next_rule(&mut self) {
        let next = self.rule.map_or(1, |rule| rule + 1);
        self.rule = (next <= self.board.rules.len()).then_some(next);
    }

    /// The next agent: none chosen, then each in turn.
    pub fn next_agent(&mut self) {
        let at = match &self.agent {
            None => 0,
            Some(agent) => self
                .agents
                .iter()
                .position(|a| a == agent)
                .map_or(0, |at| at + 1),
        };
        self.agent = self.agents.get(at).cloned();
    }

    /// The agent a spawn of `pick` names: the one chosen, else the
    /// rule's for an issue a rule takes, else none (the repo's own).
    pub fn agent_for(&self, pick: &Pick<'_>) -> Option<String> {
        match (&self.agent, pick) {
            (Some(agent), _) => Some(agent.clone()),
            (None, Pick::Issue(issue)) => match &issue.decision {
                PickupDecision::Take { agent, .. } => Some(agent.clone()),
                _ => None,
            },
            (None, Pick::Task | Pick::NewIssue) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use nit_api::pickup::RuleInfo;

    use super::*;

    fn issue(identifier: &str, agent: Option<&str>) -> PickupIssue {
        PickupIssue {
            identifier: identifier.to_string(),
            title: String::new(),
            state: "Todo".to_string(),
            decision: match agent {
                Some(agent) => PickupDecision::Take {
                    rule: 1,
                    agent: agent.to_string(),
                },
                None => PickupDecision::NoRule,
            },
        }
    }

    fn new_work() -> NewWork {
        let board = PickupRepo {
            repo: "app".to_string(),
            error: None,
            issues: vec![issue("KRO-1", Some("opus")), issue("KRO-2", None)],
            rules: vec![RuleInfo {
                rule: 1,
                agent: "opus".into(),
                draft: false,
                says: "bot".into(),
                alternatives: 0,
            }],
        };
        NewWork::new(
            "app".to_string(),
            board,
            vec!["opus".into(), "sonnet".into()],
        )
    }

    #[test]
    fn the_task_comes_first_then_the_issues_and_the_cursor_stays_on_them() {
        let mut work = new_work();
        assert_eq!(work.pick(), Pick::Task);
        work.move_by(1);
        assert_eq!(work.pick(), Pick::NewIssue);
        work.move_by(9);
        assert!(matches!(work.pick(), Pick::Issue(i) if i.identifier == "KRO-2"));
        work.move_by(-9);
        assert_eq!(work.pick(), Pick::Task);
    }

    #[test]
    fn a_new_issue_is_for_no_rule_or_each_of_the_repo_s_in_turn() {
        let mut work = new_work();
        assert_eq!(work.rule, None);
        work.next_rule();
        assert_eq!(work.rule, Some(1));
        work.next_rule();
        assert_eq!(work.rule, None);
    }

    #[test]
    fn an_issue_goes_to_its_rule_s_agent_unless_another_is_chosen() {
        let mut work = new_work();
        work.move_by(2);
        assert_eq!(work.agent_for(&work.pick()).as_deref(), Some("opus"));
        assert_eq!(work.agent_for(&Pick::Task), None);
        work.next_agent();
        work.next_agent();
        assert_eq!(work.agent_for(&work.pick()).as_deref(), Some("sonnet"));
        work.next_agent();
        assert_eq!(work.agent, None);
    }
}
