//! [`Compose`] — something you are writing in your editor: a comment
//! that starts a thread, the next message in one, or a new worker's
//! prompt.

use super::anchor::Anchor;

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
    /// A new Linear issue for `repo`, for pickup rule `rule` (or none):
    /// its first line is its title, the rest its description.
    FileIssue { repo: String, rule: Option<usize> },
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

    /// What was written, above the scissors. None if that is nothing.
    pub fn body(written: &str) -> Option<String> {
        let above = written
            .split_once(SCISSORS)
            .map_or(written, |(above, _)| above);
        let body = above.trim();
        (!body.is_empty()).then(|| body.to_string())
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
    fn a_message_with_its_scissors_removed_is_sent_whole() {
        assert_eq!(
            Compose::body("  # a heading, in markdown\n").as_deref(),
            Some("# a heading, in markdown")
        );
    }
}
