//! [`Step`] — one thing a worker's agent did, as its hook saw it: in
//! nit's words, whichever harness it was.
//!
//! A hook is given what happened on its input, in its harness's words
//! ([`Provider::step_of`] reads it). What is for showing (`subject`) is
//! worked out here; what is the record (`input`, `output`) is carried as
//! the harness gave it: tool inputs and results have no shape nit could
//! improve on.

use std::path::Path;

use serde_json::Value;

use super::harness::Provider;

/// What kind of thing an agent did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepKind {
    /// It was given a prompt.
    Prompt,
    /// It called a tool.
    Tool,
    /// It finished its turn.
    Stopped,
    /// It stopped on something only a person can answer.
    Waiting,
    /// Its conversation was compacted.
    Compacted,
}

/// How a tool call stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepStatus {
    Running,
    Ok,
    Failed,
}

/// One thing an agent did.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub kind: StepKind,
    /// The tool called, as the harness names it.
    pub tool: Option<String>,
    /// One line that says what it was about, for showing: a command's
    /// first line, a path, a pattern.
    pub subject: Option<String>,
    /// For a tool call.
    pub status: Option<StepStatus>,
    /// A prompt, whole.
    pub text: Option<String>,
    /// A tool call's whole input, as the harness gave it.
    pub input: Option<Value>,
    /// A tool call's whole result, as the harness gave it.
    pub output: Option<Value>,
    /// The harness's session it happened in.
    pub session: Option<String>,
    /// The harness's id for a tool call: what its end is matched to its
    /// start by.
    pub tool_use_id: Option<String>,
}

/// How long a subject may be, in characters.
const SUBJECT_CHARS: usize = 200;

/// The fields of a tool's input that say what it is about, in the order
/// they are looked for: whichever a tool has first is its subject.
const SUBJECT_FIELDS: &[&str] = &[
    "command",
    "file_path",
    "notebook_path",
    "pattern",
    "path",
    "url",
    "query",
    "thread",
    "description",
    "skill",
    "prompt",
];

impl Step {
    /// A step of `kind` and nothing else, in `session`.
    fn of(kind: StepKind, session: Option<String>) -> Self {
        Self {
            kind,
            tool: None,
            subject: None,
            status: None,
            text: None,
            input: None,
            output: None,
            session,
            tool_use_id: None,
        }
    }

    /// The step a Claude Code hook was given, by its event; `None` for
    /// an event that is not one.
    fn of_claude_code(hook: &Value) -> Option<Self> {
        let session = text(&hook["session_id"]);
        let event = hook["hook_event_name"].as_str()?;
        let step = match event {
            "UserPromptSubmit" => {
                let prompt = text(&hook["prompt"]);
                Self {
                    subject: prompt.as_deref().and_then(subject),
                    text: prompt,
                    ..Self::of(StepKind::Prompt, session)
                }
            }
            "PreToolUse" | "PostToolUse" | "PostToolUseFailure" => {
                let input = hook.get("tool_input").cloned();
                let cwd = hook["cwd"].as_str().map(Path::new);
                let (status, output) = match event {
                    "PreToolUse" => (StepStatus::Running, None),
                    "PostToolUse" => (StepStatus::Ok, hook.get("tool_response").cloned()),
                    _ => (StepStatus::Failed, failure(hook)),
                };
                Self {
                    tool: text(&hook["tool_name"]),
                    subject: input.as_ref().and_then(|input| subject_of(input, cwd)),
                    status: Some(status),
                    input,
                    output,
                    tool_use_id: text(&hook["tool_use_id"]),
                    ..Self::of(StepKind::Tool, session)
                }
            }
            "Stop" => Self::of(StepKind::Stopped, session),
            "Notification" => Self {
                subject: hook["message"].as_str().and_then(subject),
                ..Self::of(StepKind::Waiting, session)
            },
            "PreCompact" => Self {
                subject: hook["trigger"].as_str().and_then(subject),
                text: text(&hook["custom_instructions"]),
                ..Self::of(StepKind::Compacted, session)
            },
            _ => return None,
        };
        Some(step)
    }
}

impl Provider {
    /// The step a hook of this harness was given on its input; `None`
    /// when it is not one, or the harness's hooks are not yet read for
    /// steps (Antigravity's: what its tool hooks are given is not known
    /// yet).
    pub fn step_of(self, hook: &Value) -> Option<Step> {
        match self {
            Provider::ClaudeCode => Step::of_claude_code(hook),
            Provider::Antigravity => None,
        }
    }
}

/// A string that is there and not empty.
fn text(value: &Value) -> Option<String> {
    value.as_str().filter(|s| !s.is_empty()).map(str::to_string)
}

/// What a failed tool call came to: its error, and whether a person
/// interrupted it.
fn failure(hook: &Value) -> Option<Value> {
    let object: serde_json::Map<String, Value> = ["error", "is_interrupt"]
        .into_iter()
        .filter_map(|field| Some((field.to_string(), hook.get(field)?.clone())))
        .collect();
    (!object.is_empty()).then_some(Value::Object(object))
}

/// What a tool's input is about: the first of [`SUBJECT_FIELDS`] it
/// has, a path made relative to `cwd` where it is under it.
fn subject_of(input: &Value, cwd: Option<&Path>) -> Option<String> {
    let found = SUBJECT_FIELDS
        .iter()
        .find_map(|field| input[field].as_str().filter(|s| !s.trim().is_empty()))?;
    let found = match cwd.and_then(|cwd| Path::new(found).strip_prefix(cwd).ok()) {
        Some(relative) if !relative.as_os_str().is_empty() => relative.to_string_lossy().into(),
        _ => found.to_string(),
    };
    subject(&found)
}

/// One line for showing: the first that is not blank, cut short.
fn subject(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
    let mut cut: String = line.chars().take(SUBJECT_CHARS).collect();
    if line.chars().count() > SUBJECT_CHARS {
        cut.push('…');
    }
    Some(cut)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn hook(event: &str, extra: Value) -> Value {
        let mut hook = json!({
            "session_id": "s1",
            "transcript_path": "/c/projects/x/s1.jsonl",
            "cwd": "/work/nit",
            "hook_event_name": event,
        });
        hook.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        hook
    }

    #[test]
    fn a_tool_call_starts_running_with_its_whole_input_and_a_one_line_subject() {
        let input = json!({ "command": "\n  make check\ncargo test", "timeout": 600 });
        let step = Provider::ClaudeCode
            .step_of(&hook(
                "PreToolUse",
                json!({ "tool_name": "Bash", "tool_input": input, "tool_use_id": "toolu_1" }),
            ))
            .unwrap();
        assert_eq!(step.kind, StepKind::Tool);
        assert_eq!(step.tool.as_deref(), Some("Bash"));
        assert_eq!(step.subject.as_deref(), Some("make check"));
        assert_eq!(step.status, Some(StepStatus::Running));
        assert_eq!(step.input, Some(input));
        assert_eq!(step.output, None);
        assert_eq!(step.session.as_deref(), Some("s1"));
        assert_eq!(step.tool_use_id.as_deref(), Some("toolu_1"));
    }

    #[test]
    fn a_tool_call_ends_ok_with_its_result_or_failed_with_its_error() {
        let response = json!({ "stdout": "ok", "stderr": "" });
        let ended = Provider::ClaudeCode
            .step_of(&hook(
                "PostToolUse",
                json!({
                    "tool_name": "Bash",
                    "tool_input": { "command": "ls" },
                    "tool_response": response,
                    "tool_use_id": "toolu_1",
                }),
            ))
            .unwrap();
        assert_eq!(ended.status, Some(StepStatus::Ok));
        assert_eq!(ended.output, Some(response));

        let failed = Provider::ClaudeCode
            .step_of(&hook(
                "PostToolUseFailure",
                json!({
                    "tool_name": "Bash",
                    "tool_input": { "command": "false" },
                    "tool_use_id": "toolu_2",
                    "error": "Exit code 1",
                    "is_interrupt": false,
                }),
            ))
            .unwrap();
        assert_eq!(failed.status, Some(StepStatus::Failed));
        assert_eq!(
            failed.output,
            Some(json!({ "error": "Exit code 1", "is_interrupt": false }))
        );
    }

    #[test]
    fn a_file_is_shown_by_its_path_in_the_worktree_and_a_search_by_its_pattern() {
        let subject = |tool: &str, input: Value| {
            Provider::ClaudeCode
                .step_of(&hook(
                    "PreToolUse",
                    json!({ "tool_name": tool, "tool_input": input }),
                ))
                .unwrap()
                .subject
        };
        assert_eq!(
            subject("Edit", json!({ "file_path": "/work/nit/crates/a.rs" })).as_deref(),
            Some("crates/a.rs")
        );
        assert_eq!(
            subject("Read", json!({ "file_path": "/etc/hosts" })).as_deref(),
            Some("/etc/hosts")
        );
        assert_eq!(
            subject("Grep", json!({ "pattern": "fn main", "path": "src" })).as_deref(),
            Some("fn main")
        );
        assert_eq!(
            subject(
                "mcp__nit__thread_say",
                json!({ "thread": "t1", "body": "done" })
            )
            .as_deref(),
            Some("t1")
        );
        assert_eq!(subject("TodoWrite", json!({ "todos": [] })), None);
        let long = "x".repeat(300);
        let cut = subject("Bash", json!({ "command": long })).unwrap();
        assert_eq!(cut.chars().count(), SUBJECT_CHARS + 1);
    }

    #[test]
    fn a_prompt_a_stop_a_wait_and_a_compaction_are_each_a_step() {
        let prompt = Provider::ClaudeCode
            .step_of(&hook(
                "UserPromptSubmit",
                json!({ "prompt": "fix it\nplease" }),
            ))
            .unwrap();
        assert_eq!(prompt.kind, StepKind::Prompt);
        assert_eq!(prompt.subject.as_deref(), Some("fix it"));
        assert_eq!(prompt.text.as_deref(), Some("fix it\nplease"));

        let stop = Provider::ClaudeCode
            .step_of(&hook("Stop", json!({ "stop_hook_active": false })))
            .unwrap();
        assert_eq!(stop, Step::of(StepKind::Stopped, Some("s1".into())));

        let waiting = Provider::ClaudeCode
            .step_of(&hook(
                "Notification",
                json!({ "message": "Claude needs your permission to use Bash" }),
            ))
            .unwrap();
        assert_eq!(waiting.kind, StepKind::Waiting);
        assert_eq!(
            waiting.subject.as_deref(),
            Some("Claude needs your permission to use Bash")
        );

        let compacted = Provider::ClaudeCode
            .step_of(&hook(
                "PreCompact",
                json!({ "trigger": "auto", "custom_instructions": "" }),
            ))
            .unwrap();
        assert_eq!(compacted.kind, StepKind::Compacted);
        assert_eq!(compacted.subject.as_deref(), Some("auto"));
        assert_eq!(compacted.text, None);
    }

    #[test]
    fn an_event_that_is_not_a_step_and_antigravity_s_hooks_give_none() {
        assert_eq!(
            Provider::ClaudeCode.step_of(&hook("SessionStart", json!({}))),
            None
        );
        assert_eq!(Provider::ClaudeCode.step_of(&json!({})), None);
        assert_eq!(
            Provider::Antigravity.step_of(&json!({ "conversationId": "c1" })),
            None
        );
    }
}
