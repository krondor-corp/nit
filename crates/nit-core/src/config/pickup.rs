//! Pickup rules: which issues a repo's nit takes on by itself, and which
//! agent gets each. Part of the machine's config (see [`crate::agents`]).
//!
//! ```toml
//! max_workers = 5                      # counts only what pickup starts
//!
//! [rules.opus]                         # a rule, defined once, by name
//! agent = "opus"
//! draft = true                         # its PR opens as a draft (else ready)
//! any = [
//!   { labels = ["hard"] },
//!   { min_priority = "high" },
//! ]
//!
//! [rules.bot]
//! agent = "sonnet"
//! labels = ["bot"]                     # every alternative needs this
//! not_labels = ["needs-design"]
//! any = [
//!   { assignee = "none", max_priority = "low" },
//!   { assignee = "bot@example.com" },
//! ]
//!
//! [repos.zim]
//! base = "origin/main"                 # and copy, on_create, agent: see `RepoConfig`
//! team = "KRO"
//! project = "zim"
//! pickup = ["opus", "bot"]             # the first rule that matches takes the issue
//! ```
//!
//! An entry of a repo's `pickup` may also be a rule written in place, as
//! `[[repos.zim.pickup]]` tables were before rules had names; such a rule
//! goes by its place in the list, counting from 1.
//!
//! The conditions on a rule must all hold; `any` lists alternatives of
//! which one must. What is eligible at all (an unstarted issue with
//! nothing open blocking it) is not a rule's to say.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::de::{self, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};

use crate::checkout::Setup;
use crate::names::{AgentName, Origin, ProfileName, RepoName, RuleName, TeamKey};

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
    /// Linear's number for it: 0 is none, 1 urgent, 4 low.
    pub fn to_linear(self) -> u8 {
        match self {
            Priority::None => 0,
            Priority::Urgent => 1,
            Priority::High => 2,
            Priority::Medium => 3,
            Priority::Low => 4,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Priority::None => "none",
            Priority::Low => "low",
            Priority::Medium => "medium",
            Priority::High => "high",
            Priority::Urgent => "urgent",
        }
    }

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

    /// What an issue filed for this rule must be for it to match: its
    /// conditions, with alternative `alternative` of `any` (counting from
    /// 1; the first if none is named). Why it can't be met, if it can't.
    pub fn to_meet(&self, alternative: Option<usize>) -> Result<Meets, String> {
        let alt = match (alternative, self.any.as_slice()) {
            (_, []) => Conditions::default(),
            (None, [first, ..]) => first.clone(),
            (Some(n), any) => any
                .get(n.wrapping_sub(1))
                .cloned()
                .ok_or_else(|| format!("the rule has {} alternatives, not {n}", any.len()))?,
        };
        let mut labels: Vec<String> = Vec::new();
        for label in self.all.labels.iter().chain(&alt.labels) {
            if !labels.iter().any(|l| l.eq_ignore_ascii_case(label)) {
                labels.push(label.clone());
            }
        }
        let refused = self.all.not_labels.iter().chain(&alt.not_labels);
        if let Some(both) = refused
            .clone()
            .find(|no| labels.iter().any(|l| l.eq_ignore_ascii_case(no)))
        {
            return Err(format!("it needs the label `{both}` and must not have it"));
        }
        let assignee = match (self.all.assignee.as_deref(), alt.assignee.as_deref()) {
            (Some(a), Some(b)) if a != "any" && b != "any" && !a.eq_ignore_ascii_case(b) => {
                return Err(format!("it must be assigned to both `{a}` and `{b}`"))
            }
            (_, Some(who)) | (Some(who), None) => Assign::from_rule(who),
            (None, None) => Assign::Nobody,
        };
        let least = self.all.min_priority.max(alt.min_priority);
        let most = match (self.all.max_priority, alt.max_priority) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let priority = match (least, most) {
            (Some(least), Some(most)) if least > most => {
                return Err(format!(
                    "its priority must be at least {} and at most {}",
                    least.as_str(),
                    most.as_str()
                ))
            }
            (Some(least), _) => least,
            (None, Some(most)) => most,
            (None, None) => Priority::None,
        };
        Ok(Meets {
            labels,
            assignee,
            priority,
        })
    }

    /// In brief, what it takes: `bot · not needs-design · unassigned,
    /// at most low | bot@example.com`.
    pub fn says(&self) -> String {
        let mut parts = describe(&self.all);
        let any: Vec<String> = self.any.iter().map(|c| describe(c).join(", ")).collect();
        if !any.is_empty() {
            parts.push(any.join(" | "));
        }
        match parts.is_empty() {
            true => "any issue".to_string(),
            false => parts.join(" · "),
        }
    }
}

fn describe(c: &Conditions) -> Vec<String> {
    let mut parts: Vec<String> = c.labels.clone();
    parts.extend(c.not_labels.iter().map(|l| format!("not {l}")));
    match c.assignee.as_deref() {
        Some("none") => parts.push("unassigned".to_string()),
        Some("me") => parts.push("yours".to_string()),
        Some("any") | None => {}
        Some(who) => parts.push(who.to_string()),
    }
    if let Some(least) = c.min_priority {
        parts.push(format!("at least {}", least.as_str()));
    }
    if let Some(most) = c.max_priority {
        parts.push(format!("at most {}", most.as_str()));
    }
    parts
}

/// Who an issue filed for a rule is assigned to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Assign {
    Nobody,
    /// Whoever the Linear key is.
    Me,
    /// A person, by email or name.
    Person(String),
}

impl Assign {
    fn from_rule(who: &str) -> Self {
        match who {
            "none" | "any" => Assign::Nobody,
            "me" => Assign::Me,
            who => Assign::Person(who.to_string()),
        }
    }
}

/// What an issue must be for a rule to take it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Meets {
    pub labels: Vec<String>,
    pub assignee: Assign,
    pub priority: Priority,
}

/// An entry of a repo's `pickup`, as the file has it: a rule by its name,
/// or one written in place.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Attach {
    Named(RuleName),
    InPlace(Rule),
}

impl<'de> Deserialize<'de> for Attach {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Either;

        impl<'de> Visitor<'de> for Either {
            type Value = Attach;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a rule's name, or a rule written in place")
            }

            fn visit_str<E: de::Error>(self, raw: &str) -> Result<Attach, E> {
                RuleName::parse(raw).map(Attach::Named).map_err(E::custom)
            }

            fn visit_map<M: MapAccess<'de>>(self, map: M) -> Result<Attach, M::Error> {
                Rule::deserialize(de::value::MapAccessDeserializer::new(map)).map(Attach::InPlace)
            }
        }

        deserializer.deserialize_any(Either)
    }
}

/// A rule as a repo has it: what it goes by there, and what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attached {
    /// Its name under `[rules]`, or its place in the repo's `pickup`.
    pub name: RuleName,
    pub rule: Rule,
}

/// A repo's settings, under `[repos.<name>]`: where it is, if the config
/// declares it, how its worktrees are set up, which agent works on it,
/// where its issues are in Linear, and its pickup rules. As the file has it, `pickup` is a list of [`Attach`];
/// once the config is read, of [`Attached`].
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RepoConfig<P = Attached> {
    /// The repo on its host. With `path`, the config declares the repo:
    /// the daemon clones it there if nothing is, and registers it.
    pub origin: Option<Origin>,
    /// Where its checkout is on this machine, in full; `~` is the home
    /// directory. Given with `origin` or not at all.
    pub path: Option<PathBuf>,
    /// What new branches fork from: `origin/main`. Unset: the remote's
    /// default branch, else the main checkout's.
    pub base: Option<String>,
    /// Untracked files copied into a new worktree, from the repo root.
    pub copy: Vec<String>,
    /// Run in a new worktree, after the copy: `npm install`.
    pub on_create: Option<String>,
    /// The agent its workers run when a spawn names none.
    pub agent: Option<AgentName>,
    /// The Linear profile its issues are in: the only one, if left out.
    pub profile: Option<ProfileName>,
    /// The Linear team's key: `KRO`. Left out, its profile's.
    pub team: Option<TeamKey>,
    /// Only this project's issues.
    pub project: Option<String>,
    /// Tried in order; the first that matches takes the issue.
    pub pickup: Vec<P>,
}

impl<P> Default for RepoConfig<P> {
    fn default() -> Self {
        Self {
            origin: None,
            path: None,
            base: None,
            copy: Vec::new(),
            on_create: None,
            agent: None,
            profile: None,
            team: None,
            project: None,
            pickup: Vec::new(),
        }
    }
}

impl RepoConfig<Attach> {
    /// The repo with each rule in its `pickup` found: by name in `rules`,
    /// or by its place if written in place. Why not, if one isn't there
    /// or is listed twice.
    pub fn attach(self, rules: &BTreeMap<RuleName, Rule>) -> Result<RepoConfig, String> {
        let mut pickup: Vec<Attached> = Vec::new();
        for (at, entry) in self.pickup.into_iter().enumerate() {
            let attached = match entry {
                Attach::InPlace(rule) => Attached {
                    name: RuleName::numbered(at + 1),
                    rule,
                },
                Attach::Named(name) => {
                    let Some(rule) = rules.get(&name) else {
                        return Err(format!("there is no rule `{name}` under [rules]"));
                    };
                    if pickup.iter().any(|a| a.name == name) {
                        return Err(format!("it lists the rule `{name}` twice"));
                    }
                    Attached {
                        rule: rule.clone(),
                        name,
                    }
                }
            };
            pickup.push(attached);
        }
        Ok(RepoConfig {
            origin: self.origin,
            path: self.path,
            base: self.base,
            copy: self.copy,
            on_create: self.on_create,
            agent: self.agent,
            profile: self.profile,
            team: self.team,
            project: self.project,
            pickup,
        })
    }
}

impl RepoConfig {
    /// Where the config declares it is, if it does: its origin, and its
    /// checkout's path.
    pub fn declared(&self) -> Option<(&Origin, &Path)> {
        Some((self.origin.as_ref()?, self.path.as_deref()?))
    }

    /// How its new worktrees are set up.
    pub fn setup(&self) -> Setup {
        Setup {
            base: self.base.clone(),
            copy: self.copy.clone(),
            on_create: self.on_create.clone(),
        }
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

/// Everything pickup is configured with.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pickup {
    pub max_workers: u32,
    /// By the repo's registered name, each with its rules found.
    pub repos: BTreeMap<RepoName, RepoConfig>,
}

impl Pickup {
    /// Whether there is anything for pickup to do.
    pub fn is_on(&self) -> bool {
        self.repos.values().any(|repo| !repo.pickup.is_empty())
    }
}

#[cfg(test)]
mod meets_tests {
    use super::*;

    fn rule(toml: &str) -> Rule {
        toml::from_str(&format!("agent = \"opus\"\n{toml}")).unwrap()
    }

    #[test]
    fn a_rule_says_what_an_issue_must_be_to_be_taken_by_it() {
        let rule = rule(
            "labels = [\"bot\"]\nnot_labels = [\"design\"]\n\
             any = [{ assignee = \"none\", max_priority = \"low\" }, \
                    { assignee = \"me\", labels = [\"hard\"], min_priority = \"high\" }]",
        );
        assert_eq!(
            rule.to_meet(None),
            Ok(Meets {
                labels: vec!["bot".into()],
                assignee: Assign::Nobody,
                priority: Priority::Low,
            })
        );
        assert_eq!(
            rule.to_meet(Some(2)),
            Ok(Meets {
                labels: vec!["bot".into(), "hard".into()],
                assignee: Assign::Me,
                priority: Priority::High,
            })
        );
        assert!(rule.to_meet(Some(3)).is_err());
        assert_eq!(
            rule.says(),
            "bot · not design · unassigned, at most low | hard, yours, at least high"
        );
        let impossible = self::rule("labels = [\"x\"]\nnot_labels = [\"X\"]");
        assert!(impossible.to_meet(None).is_err());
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

    fn repo(text: &str, rules: &str) -> Result<RepoConfig, String> {
        let raw: RepoConfig<Attach> = toml::from_str(text).unwrap();
        let rules: BTreeMap<RuleName, Rule> = toml::from_str(rules).unwrap();
        raw.attach(&rules)
    }

    #[test]
    fn the_first_rule_that_matches_takes_the_issue() {
        let repo = repo(
            "team = \"KRO\"\n\
             [[pickup]]\nagent = \"opus\"\nlabels = [\"hard\"]\n\
             [[pickup]]\nagent = \"sonnet\"\nlabels = [\"bot\"]\n",
            "",
        )
        .unwrap();
        let both = labels(&["bot", "hard"]);
        let taken = repo.rule_for(&issue(&both, Priority::None, None)).unwrap();
        assert_eq!(
            (taken.name.as_str(), taken.rule.agent.as_str()),
            ("1", "opus")
        );
        let bot = labels(&["bot"]);
        let taken = repo.rule_for(&issue(&bot, Priority::None, None)).unwrap();
        assert_eq!(
            (taken.name.as_str(), taken.rule.agent.as_str()),
            ("2", "sonnet")
        );
        assert!(repo.rule_for(&issue(&[], Priority::None, None)).is_none());
    }

    #[test]
    fn a_repo_lists_rules_by_name_in_the_order_they_are_tried() {
        let rules = "[opus]\nagent = \"opus\"\nlabels = [\"hard\"]\n\
                     [bot]\nagent = \"sonnet\"\nlabels = [\"bot\"]\n";
        let repo = repo("pickup = [\"opus\", \"bot\"]\n", rules).unwrap();
        let both = labels(&["bot", "hard"]);
        let taken = repo.rule_for(&issue(&both, Priority::None, None)).unwrap();
        assert_eq!(taken.name.as_str(), "opus");
        let flipped = self::repo("pickup = [\"bot\", \"opus\"]\n", rules).unwrap();
        let taken = flipped
            .rule_for(&issue(&both, Priority::None, None))
            .unwrap();
        assert_eq!(taken.name.as_str(), "bot");
        let named = RuleName::parse("opus").unwrap();
        assert_eq!(repo.rule(&named).unwrap().rule.agent.as_str(), "opus");
    }

    #[test]
    fn a_rule_by_name_and_one_in_place_mix_and_the_one_in_place_goes_by_its_place() {
        let repo = repo(
            "pickup = [\"bot\", { agent = \"opus\", labels = [\"hard\"] }]\n",
            "[bot]\nagent = \"sonnet\"\nlabels = [\"bot\"]\n",
        )
        .unwrap();
        let names: Vec<&str> = repo.pickup.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["bot", "2"]);
    }

    #[test]
    fn a_name_with_no_rule_or_listed_twice_is_refused() {
        let missing = repo("pickup = [\"ghost\"]\n", "").unwrap_err();
        assert!(missing.contains("ghost"), "{missing}");
        let twice = repo(
            "pickup = [\"bot\", \"bot\"]\n",
            "[bot]\nagent = \"sonnet\"\n",
        )
        .unwrap_err();
        assert!(twice.contains("twice"), "{twice}");
    }
}
