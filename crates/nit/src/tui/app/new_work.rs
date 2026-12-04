//! [`NewWork`] — starting a worker in the repo the TUI is on: a task you
//! write, or one of the repo's Linear issues.

use std::iter;

use nit_api::pickup::{PickupDecision, PickupIssue, PickupRepo};

/// A line of the new-work screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick<'a> {
    /// A task you write: a branch, then a prompt.
    Task,
    Issue(&'a PickupIssue),
}

pub struct NewWork {
    pub repo: String,
    /// The repo's open issues, and what pickup would do with each.
    pub board: PickupRepo,
    /// The cursor: 0 is the task, then the issues.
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
        }
    }

    pub fn picks(&self) -> Vec<Pick<'_>> {
        let issues = self.board.issues.iter().map(Pick::Issue);
        iter::once(Pick::Task).chain(issues).collect()
    }

    pub fn pick(&self) -> Pick<'_> {
        self.picks()
            .swap_remove(self.at.min(self.board.issues.len()))
    }

    pub fn move_by(&mut self, rows: isize) {
        self.at = self
            .at
            .saturating_add_signed(rows)
            .min(self.board.issues.len());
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
            (None, Pick::Task) => None,
        }
    }
}

#[cfg(test)]
mod tests {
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
        work.move_by(9);
        assert!(matches!(work.pick(), Pick::Issue(i) if i.identifier == "KRO-2"));
        work.move_by(-9);
        assert_eq!(work.pick(), Pick::Task);
    }

    #[test]
    fn an_issue_goes_to_its_rule_s_agent_unless_another_is_chosen() {
        let mut work = new_work();
        work.move_by(1);
        assert_eq!(work.agent_for(&work.pick()).as_deref(), Some("opus"));
        assert_eq!(work.agent_for(&Pick::Task), None);
        work.next_agent();
        work.next_agent();
        assert_eq!(work.agent_for(&work.pick()).as_deref(), Some("sonnet"));
        work.next_agent();
        assert_eq!(work.agent, None);
    }
}
