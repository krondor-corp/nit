//! [`Compose`] — something you are writing in your editor: a comment
//! that starts a thread, the next message in one, or a new worker's
//! prompt.

use nit_api::linear::IssueState;

use super::anchor::Anchor;
use super::new_work::Chosen;

/// Below this line, what is in the editor is there for you to read, not
/// sent: git's own scissors.
const SCISSORS: &str = "# ------------------------ >8 ------------------------";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Compose {
    /// A new thread for a worker.
    Comment {
        repo: String,
        branch: String,
        anchor: Anchor,
        /// The snapshot its lines are of.
        snapshot: String,
    },
    /// The next message in a thread (reopening it, if it was closed),
    /// quoting lines of a snapshot when it is about them.
    Reply {
        thread: String,
        quote: Option<(Anchor, String)>,
    },
    /// A new Linear issue for `repo`: a header (its title, state and
    /// rule), then its description ([`IssueText`]).
    FileIssue { repo: String },
    /// The prompt for a new worker on `branch`.
    Spawn {
        repo: String,
        branch: String,
        agent: Option<String>,
        /// Its PR opens as a draft.
        draft: bool,
    },
}

impl Compose {
    /// What the draft's file is called: your editor goes by it.
    pub fn file(&self) -> &'static str {
        match self {
            Compose::Spawn { .. } => "prompt.md",
            Compose::FileIssue { .. } => "issue.md",
            _ => "comment.md",
        }
    }

    /// What the editor opens with: room to write, then, below the
    /// scissors, `context` to write against.
    pub fn template(heading: &str, context: &str) -> String {
        let mut text = format!(
            "\n\n{SCISSORS}\n# Write above the line; nothing from here down is sent.\n# An empty message sends nothing.\n#\n# {heading}\n"
        );
        for line in context.lines() {
            text.push_str("#   ");
            text.push_str(line);
            text.push('\n');
        }
        text
    }

    /// What a new issue opens with: its header, filled in with what was
    /// `chosen`, then room for its description; below the scissors, what
    /// its state and rule can be.
    pub fn issue_template(chosen: &Chosen, heading: &str, can_be: &str) -> String {
        let rule = chosen
            .rule
            .map_or("none".to_string(), |rule| rule.to_string());
        let state = chosen.state.map(IssueState::as_str).unwrap_or_default();
        format!(
            "---\ntitle: \nstate: {state}\nrule: {rule}\n---\n{}",
            Self::template(heading, can_be)
        )
    }

    /// What was written, above the scissors. None if that is nothing.
    pub fn body(written: &str) -> Option<String> {
        let above = written
            .split_once(SCISSORS)
            .map_or(written, |(above, _)| above);
        let body = above.trim();
        (!body.is_empty()).then(|| body.to_string())
    }
}

/// A new issue as written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IssueText {
    pub title: String,
    /// Unstarted if left empty.
    pub state: Option<IssueState>,
    /// The pickup rule, counting from 1; none if `none` or empty.
    pub rule: Option<usize>,
    pub description: String,
}

impl IssueText {
    /// Read `body` (what was written above the scissors): a header
    /// between `---` lines, then its description. Without a header its
    /// first line is its title.
    pub fn read(body: &str) -> Result<Self, String> {
        let mut lines = body.lines();
        let mut text = IssueText {
            title: String::new(),
            state: None,
            rule: None,
            description: String::new(),
        };
        if body.trim_start().starts_with("---") {
            lines.next();
            for line in lines.by_ref() {
                if line.trim() == "---" {
                    break;
                }
                let Some((key, value)) = line.split_once(':') else {
                    continue;
                };
                let value = value.trim();
                match key.trim() {
                    "title" => text.title = value.to_string(),
                    "state" if !value.is_empty() => {
                        text.state = Some(value.parse().map_err(|e| format!("state: {e}"))?);
                    }
                    "rule" => {
                        let number: String =
                            value.chars().take_while(char::is_ascii_digit).collect();
                        text.rule = match (value, number.parse()) {
                            ("" | "none", _) => None,
                            (_, Ok(n)) => Some(n),
                            (other, Err(_)) => {
                                return Err(format!(
                                    "rule: `{other}` is neither a rule's number nor none"
                                ))
                            }
                        };
                    }
                    _ => {}
                }
            }
        } else if let Some(first) = lines.next() {
            text.title = first.trim_start_matches('#').trim().to_string();
        }
        text.description = lines.collect::<Vec<_>>().join("\n").trim().to_string();
        if text.title.is_empty() {
            return Err("it has no title: nothing was filed".to_string());
        }
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_written_above_the_scissors_is_sent() {
        let template = Compose::template("On src/lib.rs:2", "let x = 1;");
        assert!(template.contains("#   let x = 1;"));
        assert_eq!(Compose::body(&template), None);
        let written = format!("rename x\n\nit's the count{template}");
        assert_eq!(
            Compose::body(&written).as_deref(),
            Some("rename x\n\nit's the count")
        );
    }

    #[test]
    fn a_new_issue_is_its_header_then_its_description() {
        let chosen = Chosen {
            state: Some(IssueState::Unstarted),
            rule: Some(1),
        };
        let template = Compose::issue_template(&chosen, "New issue · app", "rule: none, 1");
        assert!(template.starts_with("---\ntitle: \nstate: unstarted\nrule: 1\n---\n"));
        let written = template
            .replacen("title: ", "title: Add a thing", 1)
            .replacen("---\n\n", "---\n\nSo that.\n\n", 1);
        let body = Compose::body(&written).unwrap();
        assert_eq!(
            IssueText::read(&body),
            Ok(IssueText {
                title: "Add a thing".into(),
                state: Some(IssueState::Unstarted),
                rule: Some(1),
                description: "So that.".into(),
            })
        );
        assert!(
            IssueText::read(&Compose::body(&template).unwrap()).is_err(),
            "no title"
        );
        let plain = IssueText::read("# A thing\n\nwhy").unwrap();
        assert_eq!((plain.title.as_str(), plain.rule), ("A thing", None));
        assert!(IssueText::read("---\ntitle: x\nrule: two\n---").is_err());
        assert!(IssueText::read("---\ntitle: x\nstate: Todo\n---").is_err());
    }

    #[test]
    fn a_message_with_its_scissors_removed_is_sent_whole() {
        assert_eq!(
            Compose::body("  # a heading, in markdown\n").as_deref(),
            Some("# a heading, in markdown")
        );
    }
}
