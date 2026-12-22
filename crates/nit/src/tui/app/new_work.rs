//! [`NewWork`] — new work in the repo the TUI is on: a task you write, a
//! new Linear issue (for one of the repo's pickup rules, or none), a
//! worktree made outside nit (and the session in it) attached, or one of
//! its issues.

use nit_api::linear::IssueState;
use nit_api::pickup::{PickupDecision, PickupIssue, PickupProject};
use nit_api::worktrees::Stray;

/// How many lines start something new (a task, an issue, an attach)
/// before the repo's issues.
pub const NEW: usize = 3;

/// A line of the new-work screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick<'a> {
    /// A task you write: a branch, then a prompt.
    Task,
    /// A new issue you write, filed for the rule chosen.
    NewIssue,
    /// A worktree nit does not track, then a session in it, as a worker.
    Attach,
    Issue(&'a PickupIssue),
}

pub struct NewWork {
    pub repo: String,
    /// The repo's open issues, and what pickup would do with each.
    pub board: PickupProject,
    /// The cursor: 0 is the task, 1 a new issue, 2 an attach, then the
    /// issues.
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
    /// The repo's worktrees nit does not track, read when an attach
    /// starts.
    pub strays: Vec<Stray>,
    /// A task's agent, or a new issue's state then rule, before your
    /// editor; or an attach's worktree then session.
    pub wizard: Option<Wizard>,
}

/// Where starting a task, or filing a new issue, is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wizard {
    /// Choosing the agent for a task on `branch`.
    Agent { branch: String, at: usize },
    /// Choosing its state, among those the team has.
    State { at: usize },
    /// Choosing its rule (the repo's, then none), in `state`.
    Rule {
        state: Option<IssueState>,
        at: usize,
    },
    /// Choosing the worktree to attach, among the strays.
    Worktree { at: usize },
    /// Choosing the session to resume in the stray at `stray`: its
    /// sessions, then a new one.
    Session { stray: usize, at: usize },
}

/// What a filing comes to, before your editor: its state and its rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chosen {
    pub state: Option<IssueState>,
    pub rule: Option<String>,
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
    /// The worktree at `path` attached, resuming `session` (none: a new
    /// one).
    Attach {
        path: String,
        session: Option<String>,
    },
}

impl NewWork {
    pub fn new(repo: String, board: PickupProject, agents: Vec<String>) -> Self {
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
            strays: Vec::new(),
            wizard: None,
        }
    }

    pub fn picks(&self) -> Vec<Pick<'_>> {
        let issues = self.board.issues.iter().map(Pick::Issue);
        [Pick::Task, Pick::NewIssue, Pick::Attach]
            .into_iter()
            .chain(issues)
            .collect()
    }

    pub fn pick(&self) -> Pick<'_> {
        self.picks().swap_remove(self.at.min(self.last()))
    }

    pub fn move_by(&mut self, rows: isize) {
        self.at = self.at.saturating_add_signed(rows).min(self.last());
    }

    /// The last line's place.
    fn last(&self) -> usize {
        self.board.issues.len() + NEW - 1
    }

    /// Start an attach among `strays`: on the first worktree.
    pub fn start_attach(&mut self, strays: Vec<Stray>) {
        self.strays = strays;
        self.wizard = Some(Wizard::Worktree { at: 0 });
    }

    /// Start filing a new issue: on its state, at unstarted; straight
    /// to its rule if the team's states aren't
    /// known.
    pub fn start_issue(&mut self) -> Option<Chosen> {
        let states = &self.board.states;
        if states.is_empty() {
            return self.ask_rule(None);
        }
        let at = states
            .iter()
            .position(|s| *s == IssueState::Unstarted)
            .unwrap_or(0);
        self.wizard = Some(Wizard::State { at });
        None
    }

    /// Its rule next, in `state`: unless pickup never takes an issue
    /// there, or the repo has no rules, when it is done.
    fn ask_rule(&mut self, state: Option<IssueState>) -> Option<Chosen> {
        let picked_up = state.is_none_or(|s| s == IssueState::Unstarted);
        if !picked_up || self.board.rules.is_empty() {
            self.wizard = None;
            return Some(Chosen { state, rule: None });
        }
        self.wizard = Some(Wizard::Rule { state, at: 0 });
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
            Some(Wizard::State { .. }) => self.board.states.len(),
            Some(Wizard::Rule { .. }) => self.board.rules.len() + 1,
            Some(Wizard::Worktree { .. }) => self.strays.len(),
            Some(Wizard::Session { stray, .. }) => {
                self.strays.get(*stray).map_or(0, |s| s.sessions.len()) + 1
            }
            None => 0,
        }
    }

    pub fn wizard_move(&mut self, by: isize) {
        let last = self.choices().saturating_sub(1);
        if let Some(
            Wizard::Agent { at, .. }
            | Wizard::State { at }
            | Wizard::Rule { at, .. }
            | Wizard::Worktree { at }
            | Wizard::Session { at, .. },
        ) = &mut self.wizard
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
            Wizard::State { at } => {
                let state = self.board.states.get(at).copied();
                self.ask_rule(state).map(Done::Issue)
            }
            Wizard::Rule { state, at } => {
                self.wizard = None;
                let rule = self.board.rules.get(at).map(|rule| rule.rule.clone());
                Some(Done::Issue(Chosen { state, rule }))
            }
            Wizard::Worktree { at } => {
                self.wizard = Some(Wizard::Session { stray: at, at: 0 });
                None
            }
            Wizard::Session { stray, at } => {
                self.wizard = None;
                let stray = self.strays.get(stray)?;
                Some(Done::Attach {
                    path: stray.path.clone(),
                    session: stray.sessions.get(at).map(|s| s.id.clone()),
                })
            }
        }
    }

    /// `esc` in the wizard: a step back (a task's agent, to its branch;
    /// an attach's session, to its worktree), or out of it.
    pub fn wizard_back(&mut self) {
        self.wizard = match self.wizard.take() {
            Some(Wizard::Agent { branch, .. }) => {
                self.branch = Some(branch);
                None
            }
            Some(Wizard::Rule { state, .. }) if !self.board.states.is_empty() => {
                let at = self
                    .board
                    .states
                    .iter()
                    .position(|s| Some(*s) == state)
                    .unwrap_or(0);
                Some(Wizard::State { at })
            }
            Some(Wizard::Session { stray, .. }) => Some(Wizard::Worktree { at: stray }),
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
            (None, Pick::Task | Pick::NewIssue | Pick::Attach) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use nit_api::pickup::RuleInfo;
    use nit_api::worktrees::StraySession;

    use super::*;

    fn issue(identifier: &str, agent: Option<&str>) -> PickupIssue {
        PickupIssue {
            identifier: identifier.to_string(),
            title: String::new(),
            state: IssueState::Unstarted,
            decision: match agent {
                Some(agent) => PickupDecision::Take {
                    rule: "opus".into(),
                    agent: agent.to_string(),
                },
                None => PickupDecision::NoRule,
            },
        }
    }

    fn new_work() -> NewWork {
        let board = PickupProject {
            project: "app".to_string(),
            repo: Some("app".to_string()),
            away: None,
            error: None,
            issues: vec![issue("KRO-1", Some("opus")), issue("KRO-2", None)],
            rules: vec![RuleInfo {
                rule: "opus".into(),
                agent: "opus".into(),
                draft: false,
                says: "bot".into(),
                alternatives: 0,
            }],
            states: vec![IssueState::Backlog, IssueState::Unstarted],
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
        work.move_by(1);
        assert_eq!(work.pick(), Pick::Attach);
        work.move_by(9);
        assert!(matches!(work.pick(), Pick::Issue(i) if i.identifier == "KRO-2"));
        work.move_by(-9);
        assert_eq!(work.pick(), Pick::Task);
    }

    #[test]
    fn a_new_issue_asks_its_state_then_its_rule_unless_pickup_never_takes_it_there() {
        let mut work = new_work();
        assert_eq!(work.start_issue(), None);
        assert_eq!(work.wizard, Some(Wizard::State { at: 1 }), "on unstarted");
        assert_eq!(work.wizard_next(), None);
        assert_eq!(work.choices(), 2, "rule opus, and none");
        assert_eq!(
            work.wizard_next(),
            Some(Done::Issue(Chosen {
                state: Some(IssueState::Unstarted),
                rule: Some("opus".into())
            }))
        );

        // In backlog, pickup never takes it: no rule is asked.
        work.start_issue();
        work.wizard_move(-1);
        assert_eq!(
            work.wizard_next(),
            Some(Done::Issue(Chosen {
                state: Some(IssueState::Backlog),
                rule: None
            }))
        );

        // esc steps back, then out.
        work.start_issue();
        work.wizard_next();
        work.wizard_back();
        assert_eq!(work.wizard, Some(Wizard::State { at: 1 }));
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
        work.move_by(3);
        assert_eq!(work.agent_for(&work.pick()).as_deref(), Some("opus"));
        assert_eq!(work.agent_for(&Pick::Task), None);
        work.next_agent();
        work.next_agent();
        assert_eq!(work.agent_for(&work.pick()).as_deref(), Some("sonnet"));
        work.next_agent();
        assert_eq!(work.agent, None);
    }

    fn stray(branch: &str, sessions: &[&str]) -> Stray {
        Stray {
            path: format!("/code/{branch}"),
            branch: branch.to_string(),
            head: "0123abcd".to_string(),
            sessions: sessions
                .iter()
                .map(|id| StraySession {
                    id: id.to_string(),
                    written_at: "2026-12-22T10:00:00Z".to_string(),
                    first_prompt: None,
                    copied: false,
                })
                .collect(),
            running: None,
        }
    }

    #[test]
    fn an_attach_asks_its_worktree_then_a_session_or_a_new_one_and_esc_steps_back() {
        let board = PickupProject {
            project: "app".to_string(),
            repo: Some("app".to_string()),
            away: None,
            error: None,
            issues: Vec::new(),
            rules: Vec::new(),
            states: Vec::new(),
        };
        let mut work = NewWork::new("app".into(), board, Vec::new());
        work.start_attach(vec![stray("busy", &["s2", "s1"]), stray("quiet", &[])]);
        assert_eq!(work.choices(), 2);
        work.wizard_move(1);
        assert_eq!(work.wizard_next(), None);
        assert_eq!(work.wizard, Some(Wizard::Session { stray: 1, at: 0 }));
        assert_eq!(work.choices(), 1, "a new session, only");
        work.wizard_back();
        assert_eq!(work.wizard, Some(Wizard::Worktree { at: 1 }));
        work.wizard_move(-1);
        work.wizard_next();
        assert_eq!(work.choices(), 3, "two sessions, and a new one");
        work.wizard_move(1);
        assert_eq!(
            work.wizard_next(),
            Some(Done::Attach {
                path: "/code/busy".into(),
                session: Some("s1".into())
            })
        );
        work.start_attach(vec![stray("busy", &["s2"])]);
        work.wizard_next();
        work.wizard_move(9);
        assert_eq!(
            work.wizard_next(),
            Some(Done::Attach {
                path: "/code/busy".into(),
                session: None
            })
        );
        work.start_attach(Vec::new());
        work.wizard_back();
        assert_eq!(work.wizard, None);
    }
}
