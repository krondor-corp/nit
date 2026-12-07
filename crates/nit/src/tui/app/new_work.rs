//! [`NewWork`] — new work in the repo the TUI is on: a task you write, a
//! new Linear issue (for one of the repo's pickup rules, or none), or one
//! of its issues.

use nit_api::linear::StateType;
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
    /// Each agent's model, by name, where it names one.
    pub models: Vec<(String, String)>,
    /// The agent a spawn naming none gets.
    pub default_agent: Option<String>,
    /// The agent chosen, if one was: else the repo's, or the rule's.
    pub agent: Option<String>,
    /// The branch being typed for a task, once it is asked for.
    pub branch: Option<String>,
    /// Whether what it starts opens its PR as a draft, heard only while
    /// a draft (else ready for review).
    pub draft: bool,
    /// A task's agent, or a new issue's status then rule, before your
    /// editor.
    pub wizard: Option<Wizard>,
}

/// Where starting a task, or filing a new issue, is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wizard {
    /// Choosing the agent for a task on `branch`.
    Agent { branch: String, at: usize },
    /// Choosing its status, among the team's states.
    Status { at: usize },
    /// Choosing its rule (the repo's, then none), in `status`.
    Rule { status: Option<String>, at: usize },
}

/// What a filing comes to, before your editor: its status and its rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub status: Option<String>,
    pub rule: Option<usize>,
}

/// What the wizard comes to, before your editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Done {
    /// A task on `branch`, for `agent`.
    Task {
        branch: String,
        agent: String,
    },
    Issue(Chosen),
}

impl NewWork {
    pub fn new(repo: String, board: PickupRepo, agents: Vec<String>) -> Self {
        Self {
            repo,
            board,
            at: 0,
            agents,
            models: Vec::new(),
            default_agent: None,
            agent: None,
            branch: None,
            draft: false,
            wizard: None,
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

    /// Start filing a new issue: on its status, at the team's first
    /// unstarted one; straight to its rule if the team's states aren't
    /// known.
    pub fn start_issue(&mut self) -> Option<Chosen> {
        let states = &self.board.states;
        if states.is_empty() {
            return self.ask_rule(None);
        }
        let at = states
            .iter()
            .position(|s| s.r#type == StateType::Unstarted)
            .unwrap_or(0);
        self.wizard = Some(Wizard::Status { at });
        None
    }

    /// Its rule next, in `status`: unless pickup never takes an issue
    /// there, or the repo has no rules, when it is done.
    fn ask_rule(&mut self, status: Option<String>) -> Option<Chosen> {
        let picked_up = match &status {
            None => true,
            Some(name) => self
                .board
                .states
                .iter()
                .any(|s| &s.name == name && s.r#type == StateType::Unstarted),
        };
        if !picked_up || self.board.rules.is_empty() {
            self.wizard = None;
            return Some(Chosen { status, rule: None });
        }
        self.wizard = Some(Wizard::Rule { status, at: 0 });
        None
    }

    /// Start a task on `branch`: on its agent, at the default one. With
    /// no agents to choose from, it is done.
    pub fn start_task(&mut self, branch: String) -> Option<Done> {
        if self.agents.is_empty() {
            return Some(Done::Task {
                branch,
                agent: String::new(),
            });
        }
        let at = self
            .default_agent
            .as_ref()
            .and_then(|d| self.agents.iter().position(|a| a == d))
            .unwrap_or(0);
        self.wizard = Some(Wizard::Agent { branch, at });
        None
    }

    /// An agent's model, if it names one.
    pub fn model(&self, agent: &str) -> Option<&str> {
        self.models
            .iter()
            .find(|(name, _)| name == agent)
            .map(|(_, model)| model.as_str())
    }

    /// How many choices the wizard's step has: the agents, the states, or
    /// the rules and none.
    pub fn choices(&self) -> usize {
        match &self.wizard {
            Some(Wizard::Agent { .. }) => self.agents.len(),
            Some(Wizard::Status { .. }) => self.board.states.len(),
            Some(Wizard::Rule { .. }) => self.board.rules.len() + 1,
            None => 0,
        }
    }

    pub fn wizard_move(&mut self, by: isize) {
        let last = self.choices().saturating_sub(1);
        if let Some(Wizard::Agent { at, .. } | Wizard::Status { at } | Wizard::Rule { at, .. }) =
            &mut self.wizard
        {
            *at = at.saturating_add_signed(by).min(last);
        }
    }

    /// `enter` in the wizard: on to its next step, or what was chosen
    /// once there is none.
    pub fn wizard_next(&mut self) -> Option<Done> {
        match self.wizard.clone()? {
            Wizard::Agent { branch, at } => {
                self.wizard = None;
                let agent = self.agents.get(at).cloned().unwrap_or_default();
                Some(Done::Task { branch, agent })
            }
            Wizard::Status { at } => {
                let status = self.board.states.get(at).map(|s| s.name.clone());
                self.ask_rule(status).map(Done::Issue)
            }
            Wizard::Rule { status, at } => {
                self.wizard = None;
                let rule = (at < self.board.rules.len()).then_some(at + 1);
                Some(Done::Issue(Chosen { status, rule }))
            }
        }
    }

    /// `esc` in the wizard: a step back (a task's agent, to its branch),
    /// or out of it.
    pub fn wizard_back(&mut self) {
        self.wizard = match self.wizard.take() {
            Some(Wizard::Agent { branch, .. }) => {
                self.branch = Some(branch);
                None
            }
            Some(Wizard::Rule { status, .. }) if !self.board.states.is_empty() => {
                let at = self
                    .board
                    .states
                    .iter()
                    .position(|s| Some(&s.name) == status.as_ref())
                    .unwrap_or(0);
                Some(Wizard::Status { at })
            }
            _ => None,
        };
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
    use nit_api::linear::WorkflowState;
    use nit_api::pickup::RuleInfo;

    use super::*;

    fn state(name: &str, r#type: StateType) -> WorkflowState {
        WorkflowState {
            id: name.to_lowercase(),
            name: name.to_string(),
            r#type,
        }
    }

    fn issue(identifier: &str, agent: Option<&str>) -> PickupIssue {
        PickupIssue {
            identifier: identifier.to_string(),
            title: String::new(),
            state: state("Todo", StateType::Unstarted),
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
            states: vec![
                state("Backlog", StateType::Backlog),
                state("Todo", StateType::Unstarted),
            ],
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
    fn a_new_issue_asks_its_status_then_its_rule_unless_pickup_never_takes_it_there() {
        let mut work = new_work();
        assert_eq!(work.start_issue(), None);
        assert_eq!(work.wizard, Some(Wizard::Status { at: 1 }), "on Todo");
        assert_eq!(work.wizard_next(), None);
        assert_eq!(work.choices(), 2, "rule 1, and none");
        assert_eq!(
            work.wizard_next(),
            Some(Done::Issue(Chosen {
                status: Some("Todo".into()),
                rule: Some(1)
            }))
        );

        // In Backlog, pickup never takes it: no rule is asked.
        work.start_issue();
        work.wizard_move(-1);
        assert_eq!(
            work.wizard_next(),
            Some(Done::Issue(Chosen {
                status: Some("Backlog".into()),
                rule: None
            }))
        );

        // esc steps back, then out.
        work.start_issue();
        work.wizard_next();
        work.wizard_back();
        assert_eq!(work.wizard, Some(Wizard::Status { at: 1 }));
        work.wizard_back();
        assert_eq!(work.wizard, None);
    }

    #[test]
    fn a_task_asks_its_agent_starting_on_the_default_and_esc_goes_back_to_its_branch() {
        let mut work = new_work();
        work.default_agent = Some("sonnet".into());
        assert_eq!(work.start_task("try/one".into()), None);
        assert_eq!(
            work.wizard,
            Some(Wizard::Agent {
                branch: "try/one".into(),
                at: 1
            })
        );
        work.wizard_move(-1);
        assert_eq!(
            work.wizard_next(),
            Some(Done::Task {
                branch: "try/one".into(),
                agent: "opus".into()
            })
        );
        work.start_task("try/two".into());
        work.wizard_back();
        assert_eq!(
            (work.wizard.clone(), work.branch.as_deref()),
            (None, Some("try/two"))
        );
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
