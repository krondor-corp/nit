//! Pickup rules: which issues a repo's nit takes on by itself, and which
//! agent gets each. Part of the machine's config (see [`crate::agents`]).
//!
//! ```toml
//! max_workers = 5                      # counts only what pickup starts
//!
//! [repos.zim]
//! base = "origin/main"                 # and copy, on_create, agent: see `RepoConfig`
//! team = "KRO"
//! project = "zim"
//!
//! [[repos.zim.pickup]]                 # the first rule that matches takes the issue
//! agent = "opus"
//! draft = true                         # its PR opens as a draft (else ready)
//! any = [
//!   { labels = ["hard"] },
//!   { min_priority = "high" },
//! ]
//!
//! [[repos.zim.pickup]]
//! agent = "sonnet"
//! labels = ["bot"]                     # every alternative needs this
//! not_labels = ["needs-design"]
//! any = [
//!   { assignee = "none", max_priority = "low" },
//!   { assignee = "bot@example.com" },
//! ]
//! ```
//!
//! The conditions on a rule must all hold; `any` lists alternatives of
//! which one must. What is eligible at all (an unstarted issue with
//! nothing open blocking it) is not a rule's to say.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::checkout::Setup;
use crate::names::{AgentName, RepoName, TeamKey};

/// How many workers pickup runs at once when the config doesn't say.
pub const DEFAULT_MAX_WORKERS: u32 = 3;

/// How pressing an issue is, least first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    None,
    Low,
    Medium,
    High,
    Urgent,
}

impl Priority {
    /// Linear's number for a priority: 0 is none, 1 urgent, 4 low.
    pub fn from_linear(number: u8) -> Self {
        match number {
            1 => Priority::Urgent,
            2 => Priority::High,
            3 => Priority::Medium,
            4 => Priority::Low,
            _ => Priority::None,
        }
    }
}

/// Who an issue is assigned to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub email: Option<String>,
}

/// What a rule looks at in an issue.
#[derive(Debug, Clone)]
pub struct Candidate<'a> {
    pub labels: &'a [String],
    pub priority: Priority,
    pub assignee: Option<&'a Person>,
    /// The Linear user the connection's key belongs to: who `me` is.
    pub me: &'a str,
}

/// Conditions an issue must meet, all of them. One left out is not
/// asked.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Conditions {
    /// Every one of these labels.
    pub labels: Vec<String>,
    /// None of these.
    pub not_labels: Vec<String>,
    /// `me`, `none`, `any`, or a person's email or name.
    pub assignee: Option<String>,
    /// This pressing or more.
    pub min_priority: Option<Priority>,
    /// This pressing or less.
    pub max_priority: Option<Priority>,
}

impl Conditions {
    pub fn hold(&self, issue: &Candidate<'_>) -> bool {
        let has = |label: &String| issue.labels.iter().any(|l| l.eq_ignore_ascii_case(label));
        self.labels.iter().all(has)
            && !self.not_labels.iter().any(has)
            && self
                .min_priority
                .is_none_or(|least| issue.priority >= least)
            && self.max_priority.is_none_or(|most| issue.priority <= most)
            && self
                .assignee
                .as_deref()
                .is_none_or(|who| match (who, issue.assignee) {
                    ("any", _) => true,
                    ("none", assignee) => assignee.is_none(),
                    (_, None) => false,
                    ("me", Some(person)) => person.id == issue.me,
                    (who, Some(person)) => {
                        person.name.eq_ignore_ascii_case(who)
                            || person
                                .email
                                .as_deref()
                                .is_some_and(|email| email.eq_ignore_ascii_case(who))
                    }
                })
    }
}

/// One rule: the agent that gets an issue, and when.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Which of the machine's agents works the issue.
    pub agent: AgentName,
    /// Whether its worker opens its PR as a draft, heard only while it is
    /// one (else ready for review, heard while open).
    #[serde(default)]
    pub draft: bool,
    /// What every issue this rule takes must meet.
    #[serde(flatten)]
    pub all: Conditions,
    /// Alternatives: one of them must hold as well. With none listed,
    /// `all` is the whole rule.
    #[serde(default)]
    pub any: Vec<Conditions>,
}

impl Rule {
    pub fn matches(&self, issue: &Candidate<'_>) -> bool {
        self.all.hold(issue) && (self.any.is_empty() || self.any.iter().any(|c| c.hold(issue)))
    }
}

/// A repo's settings, under `[repos.<name>]`: how its worktrees are set
/// up, which agent works on it, where its issues are in Linear, and its
/// pickup rules.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RepoConfig {
    /// What new branches fork from: `origin/main`. Unset: the remote's
    /// default branch, else the main checkout's.
    pub base: Option<String>,
    /// Untracked files copied into a new worktree, from the repo root.
    pub copy: Vec<String>,
    /// Run in a new worktree, after the copy: `npm install`.
    pub on_create: Option<String>,
    /// The agent its workers run when a spawn names none.
    pub agent: Option<AgentName>,
    /// The Linear team's key: `KRO`.
    pub team: Option<TeamKey>,
    /// Only this project's issues.
    pub project: Option<String>,
    /// Tried in order; the first that matches takes the issue.
    pub pickup: Vec<Rule>,
}

impl RepoConfig {
    /// How its new worktrees are set up.
    pub fn setup(&self) -> Setup {
        Setup {
            base: self.base.clone(),
            copy: self.copy.clone(),
            on_create: self.on_create.clone(),
        }
    }

    /// The first rule that takes `issue`, and where it is in the list
    /// (counting from 1, as a person would).
    pub fn rule_for(&self, issue: &Candidate<'_>) -> Option<(usize, &Rule)> {
        self.pickup
            .iter()
            .enumerate()
            .find(|(_, rule)| rule.matches(issue))
            .map(|(at, rule)| (at + 1, rule))
    }
}

/// Everything pickup is configured with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pickup {
    pub max_workers: u32,
    /// By the repo's registered name.
    pub repos: BTreeMap<RepoName, RepoConfig>,
}

impl Pickup {
    /// Whether there is anything for pickup to do.
    pub fn is_on(&self) -> bool {
        self.repos.values().any(|repo| !repo.pickup.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(text: &str) -> Rule {
        toml::from_str(text).unwrap()
    }

    fn ada() -> Person {
        Person {
            id: "u-ada".to_string(),
            name: "Ada".to_string(),
            email: Some("ada@example.com".to_string()),
        }
    }

    fn issue<'a>(
        labels: &'a [String],
        priority: Priority,
        assignee: Option<&'a Person>,
    ) -> Candidate<'a> {
        Candidate {
            labels,
            priority,
            assignee,
            me: "u-bot",
        }
    }

    fn labels(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn the_conditions_on_a_rule_must_all_hold() {
        let rule = rule("agent = \"a\"\nlabels = [\"bot\"]\nnot_labels = [\"needs-design\"]\n");
        assert!(rule.matches(&issue(&labels(&["Bot", "ui"]), Priority::None, None)));
        assert!(!rule.matches(&issue(&labels(&["ui"]), Priority::None, None)));
        let both = labels(&["bot", "needs-design"]);
        assert!(!rule.matches(&issue(&both, Priority::None, None)));
    }

    #[test]
    fn one_of_a_rule_s_alternatives_must_hold_as_well() {
        // "Unassigned low-priority issues, or anything assigned to Ada."
        let rule = rule(
            "agent = \"a\"\nlabels = [\"bot\"]\nany = [\n  \
             { assignee = \"none\", max_priority = \"low\" },\n  \
             { assignee = \"ada@example.com\" },\n]\n",
        );
        let bot = labels(&["bot"]);
        let ada = ada();
        assert!(rule.matches(&issue(&bot, Priority::Low, None)));
        assert!(rule.matches(&issue(&bot, Priority::None, None)));
        assert!(!rule.matches(&issue(&bot, Priority::High, None)));
        assert!(rule.matches(&issue(&bot, Priority::Urgent, Some(&ada))));
        // The shared condition still applies to every alternative.
        assert!(!rule.matches(&issue(&[], Priority::Low, None)));
    }

    #[test]
    fn an_assignee_is_me_nobody_anybody_or_a_person() {
        let ada = ada();
        let bot = Person {
            id: "u-bot".to_string(),
            name: "Bot".to_string(),
            email: None,
        };
        for (who, assignee, takes) in [
            ("me", Some(&bot), true),
            ("me", Some(&ada), false),
            ("me", None, false),
            ("none", None, true),
            ("none", Some(&ada), false),
            ("any", Some(&ada), true),
            ("any", None, true),
            ("ada", Some(&ada), true),
            ("ADA@example.com", Some(&ada), true),
            ("grace", Some(&ada), false),
        ] {
            let rule = rule(&format!("agent = \"a\"\nassignee = \"{who}\"\n"));
            let got = rule.matches(&issue(&[], Priority::None, assignee));
            assert_eq!(got, takes, "{who} against {assignee:?}");
        }
    }

    #[test]
    fn priorities_are_thresholds() {
        let pressing = rule("agent = \"a\"\nmin_priority = \"high\"\n");
        let quiet = rule("agent = \"a\"\nmax_priority = \"low\"\n");
        for (priority, is_pressing, is_quiet) in [
            (Priority::from_linear(1), true, false),
            (Priority::from_linear(2), true, false),
            (Priority::from_linear(3), false, false),
            (Priority::from_linear(4), false, true),
            (Priority::from_linear(0), false, true),
        ] {
            assert_eq!(pressing.matches(&issue(&[], priority, None)), is_pressing);
            assert_eq!(quiet.matches(&issue(&[], priority, None)), is_quiet);
        }
    }

    #[test]
    fn the_first_rule_that_matches_takes_the_issue() {
        let repo: RepoConfig = toml::from_str(
            "team = \"KRO\"\n\
             [[pickup]]\nagent = \"opus\"\nlabels = [\"hard\"]\n\
             [[pickup]]\nagent = \"sonnet\"\nlabels = [\"bot\"]\n",
        )
        .unwrap();
        let both = labels(&["bot", "hard"]);
        let (at, rule) = repo.rule_for(&issue(&both, Priority::None, None)).unwrap();
        assert_eq!((at, rule.agent.as_str()), (1, "opus"));
        let bot = labels(&["bot"]);
        let (at, rule) = repo.rule_for(&issue(&bot, Priority::None, None)).unwrap();
        assert_eq!((at, rule.agent.as_str()), (2, "sonnet"));
        assert!(repo.rule_for(&issue(&[], Priority::None, None)).is_none());
    }
}
