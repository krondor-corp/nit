//! Pickup rules: which issues of a project nit takes on by itself, and
//! which agent gets each. Part of the machine's config (see
//! [`crate::config`]).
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
//! [profiles.krondor]
//! key_file = "~/.config/nit/linear-krondor"
//! pickup = ["opus", "bot"]             # every project in it, unless it has its own
//!
//! [projects.zim]                       # see `project`
//! profile = "krondor"
//! linear_project = "zim"
//! pickup = ["bot"]                     # the first rule that matches takes the issue
//! ```
//!
//! The conditions on a rule must all hold; `any` lists alternatives of
//! which one must. What is eligible at all (an unstarted issue with
//! nothing open blocking it) is not a rule's to say.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::names::{AgentName, RuleName};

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

/// A rule as a project has it: what it goes by there, and what it says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attached {
    /// Its name: under `[rules]`, or the one its profile gives it.
    pub name: RuleName,
    pub rule: Rule,
}

/// A rule as a profile writes it, under `[[profiles.<name>.rules]]`: named
/// where it is written, and tried in the order written. Its agent is the
/// profile's when it names none.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OwnRule {
    pub name: RuleName,
    #[serde(default)]
    pub agent: Option<AgentName>,
    #[serde(default)]
    pub draft: bool,
    #[serde(flatten)]
    pub all: Conditions,
    #[serde(default)]
    pub any: Vec<Conditions>,
}

impl OwnRule {
    /// The rule it is, with `default` for the agent it does not name.
    fn attached(&self, default: &AgentName) -> Attached {
        Attached {
            name: self.name.clone(),
            rule: Rule {
                agent: self.agent.clone().unwrap_or_else(|| default.clone()),
                draft: self.draft,
                all: self.all.clone(),
                any: self.any.clone(),
            },
        }
    }
}

/// A profile's own rules, in the order it writes them, each with
/// `default` for the agent it does not name. Why not, if two share a
/// name.
pub(super) fn own(rules: &[OwnRule], default: &AgentName) -> Result<Vec<Attached>, String> {
    let mut attached: Vec<Attached> = Vec::new();
    for rule in rules {
        if attached.iter().any(|a| a.name == rule.name) {
            return Err(format!("two rules are called `{}`", rule.name));
        }
        attached.push(rule.attached(default));
    }
    Ok(attached)
}

/// The rules of `own` that `names` lists, in `own`'s order: a repo's
/// narrower list of its profile's rules. Why not, if one isn't the
/// profile's or is listed twice.
pub(super) fn narrowed(names: &[RuleName], own: &[Attached]) -> Result<Vec<Attached>, String> {
    for (at, name) in names.iter().enumerate() {
        if !own.iter().any(|a| &a.name == name) {
            return Err(format!("its profile has no rule `{name}`"));
        }
        if names[..at].contains(name) {
            return Err(format!("it lists the rule `{name}` twice"));
        }
    }
    Ok(own
        .iter()
        .filter(|a| names.contains(&a.name))
        .cloned()
        .collect())
}

/// Each rule `names` lists, found in `rules`. Why not, if one isn't
/// there or is listed twice.
pub fn attach(
    names: &[RuleName],
    rules: &BTreeMap<RuleName, Rule>,
) -> Result<Vec<Attached>, String> {
    let mut pickup: Vec<Attached> = Vec::new();
    for name in names {
        let Some(rule) = rules.get(name) else {
            return Err(format!("there is no rule `{name}` under [rules]"));
        };
        if pickup.iter().any(|a| &a.name == name) {
            return Err(format!("it lists the rule `{name}` twice"));
        }
        pickup.push(Attached {
            name: name.clone(),
            rule: rule.clone(),
        });
    }
    Ok(pickup)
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

    /// The rules a `pickup = [...]` list attaches, given `[rules]`.
    fn repo(text: &str, rules: &str) -> Result<Vec<Attached>, String> {
        #[derive(Deserialize)]
        struct List {
            pickup: Vec<RuleName>,
        }
        let list: List = toml::from_str(text).unwrap();
        let rules: BTreeMap<RuleName, Rule> = toml::from_str(rules).unwrap();
        attach(&list.pickup, &rules)
    }

    fn rule_for<'a>(rules: &'a [Attached], issue: &Candidate<'_>) -> Option<&'a Attached> {
        rules.iter().find(|a| a.rule.matches(issue))
    }

    #[test]
    fn a_project_lists_rules_by_name_and_the_first_that_matches_takes_the_issue() {
        let rules = "[opus]\nagent = \"opus\"\nlabels = [\"hard\"]\n\
                     [bot]\nagent = \"sonnet\"\nlabels = [\"bot\"]\n";
        let repo = repo("pickup = [\"opus\", \"bot\"]\n", rules).unwrap();
        let both = labels(&["bot", "hard"]);
        let taken = rule_for(&repo, &issue(&both, Priority::None, None)).unwrap();
        assert_eq!(taken.name.as_str(), "opus");
        assert!(rule_for(&repo, &issue(&[], Priority::None, None)).is_none());
        let flipped = self::repo("pickup = [\"bot\", \"opus\"]\n", rules).unwrap();
        let taken = rule_for(&flipped, &issue(&both, Priority::None, None)).unwrap();
        assert_eq!(taken.name.as_str(), "bot");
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
