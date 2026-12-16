//! [`Provider::transcript_line`] — a line of a harness's transcript, read
//! into nit's words: what the agent said (no hook carries it), the tool
//! calls it made and how they ended, and what its turn cost in tokens.
//!
//! A transcript is the harness's own record of a session, one JSON line
//! a message, appended as it happens. Claude Code's is not documented,
//! and has changed between releases, so what is read of it is as little
//! as nit needs, and a line it cannot read is the daemon's to skip, not
//! to fail on.

use std::path::Path;

use nit_api::workers::{Step, StepKind, StepStatus};
use serde_json::Value;

use super::harness::Provider;
use super::step::{bare, subject, subject_of, text};

/// What one line of a transcript says, in nit's words.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Transcribed {
    /// The harness's id for the line: a step read from it is known by it,
    /// so it is never kept twice.
    pub id: Option<String>,
    /// RFC 3339: when the harness wrote it.
    pub at: Option<String>,
    /// What it says was done: what the agent said (`said`), a tool call
    /// it started (`running`), a call's end (`ok` or `failed`, known by
    /// its `tool_use_id` alone).
    pub steps: Vec<Step>,
    /// What the model's message it is part of cost, in tokens.
    pub usage: Option<Usage>,
}

/// The tokens one of the model's messages took. A message written over
/// several lines carries its usage on each: it is the same message, by
/// its `message` id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Usage {
    /// The model's id for the message.
    pub message: String,
    pub model: Option<String>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_creation_input_tokens: u64,
    pub cache_read_input_tokens: u64,
}

/// A line of a transcript that could not be read: why.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("a transcript line that can't be read: {0}")]
pub struct TranscriptError(String);

impl Provider {
    /// Where a hook of this harness was told its session's transcript is;
    /// `None` for a harness whose transcript nit does not read.
    pub fn transcript_of(self, hook: &Value) -> Option<&str> {
        match self {
            Provider::ClaudeCode => hook["transcript_path"].as_str().filter(|p| !p.is_empty()),
            Provider::Antigravity => None,
        }
    }

    /// One line of this harness's transcript, read: nothing for a line
    /// that says nothing nit keeps.
    pub fn transcript_line(self, line: &str) -> Result<Transcribed, TranscriptError> {
        match self {
            Provider::ClaudeCode => claude_code_line(line),
            Provider::Antigravity => Ok(Transcribed::default()),
        }
    }
}

fn claude_code_line(line: &str) -> Result<Transcribed, TranscriptError> {
    if line.trim().is_empty() {
        return Ok(Transcribed::default());
    }
    let line: Value =
        serde_json::from_str(line).map_err(|e| TranscriptError(format!("not JSON: {e}")))?;
    let kind = line["type"].as_str();
    // A subagent's conversation is its own: what it says is not the
    // worker's agent's.
    if line["isSidechain"].as_bool() == Some(true) || !matches!(kind, Some("assistant" | "user")) {
        return Ok(Transcribed::default());
    }
    let message = &line["message"];
    let blocks = match &message["content"] {
        Value::Array(blocks) => blocks.as_slice(),
        Value::String(said) if kind == Some("assistant") => {
            return Ok(Transcribed {
                steps: said_step(said, &line).into_iter().collect(),
                usage: usage(message),
                ..read_line(&line)
            });
        }
        // A person's prompt: its hook reports it.
        Value::String(_) => return Ok(Transcribed::default()),
        _ => return Err(TranscriptError(format!("a {kind:?} line with no content"))),
    };
    let session = text(&line["sessionId"]);
    let cwd = line["cwd"].as_str().map(Path::new);
    let mut steps = Vec::new();
    let mut said = Vec::new();
    for block in blocks {
        match (kind, block["type"].as_str()) {
            (Some("assistant"), Some("text")) => {
                if let Some(text) = block["text"].as_str() {
                    said.push(text);
                }
            }
            (Some("assistant"), Some("tool_use")) => {
                let input = block.get("input").cloned();
                steps.push(Step {
                    tool: text(&block["name"]),
                    subject: input.as_ref().and_then(|input| subject_of(input, cwd)),
                    status: Some(StepStatus::Running),
                    input,
                    tool_use_id: text(&block["id"]),
                    ..bare(StepKind::Tool, session.clone())
                });
            }
            (Some("user"), Some("tool_result")) => {
                let failed = block["is_error"].as_bool() == Some(true);
                steps.push(Step {
                    status: Some(if failed {
                        StepStatus::Failed
                    } else {
                        StepStatus::Ok
                    }),
                    output: block.get("content").cloned(),
                    tool_use_id: text(&block["tool_use_id"]),
                    ..bare(StepKind::Tool, session.clone())
                });
            }
            _ => {}
        }
    }
    // What it said comes before the calls it makes in the same line.
    if let Some(step) = said_step(&said.join("\n\n"), &line) {
        steps.insert(0, step);
    }
    Ok(Transcribed {
        steps,
        usage: (kind == Some("assistant"))
            .then(|| usage(message))
            .flatten(),
        ..read_line(&line)
    })
}

/// A line's id and when it was written.
fn read_line(line: &Value) -> Transcribed {
    Transcribed {
        id: text(&line["uuid"]),
        at: text(&line["timestamp"]),
        ..Transcribed::default()
    }
}

/// What the agent said, whole, as a step; `None` when it said nothing.
fn said_step(said: &str, line: &Value) -> Option<Step> {
    if said.trim().is_empty() {
        return None;
    }
    Some(Step {
        subject: subject(said),
        text: Some(said.to_string()),
        ..bare(StepKind::Said, text(&line["sessionId"]))
    })
}

/// The tokens a model's message took, when it says; none for one the
/// harness made up itself (an error it shows as the model's).
fn usage(message: &Value) -> Option<Usage> {
    let id = text(&message["id"])?;
    let model = text(&message["model"]);
    if model.as_deref() == Some("<synthetic>") {
        return None;
    }
    let usage = message.get("usage")?;
    let count = |field: &str| usage[field].as_u64().unwrap_or(0);
    Some(Usage {
        message: id,
        model,
        input_tokens: count("input_tokens"),
        output_tokens: count("output_tokens"),
        cache_creation_input_tokens: count("cache_creation_input_tokens"),
        cache_read_input_tokens: count("cache_read_input_tokens"),
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn line(value: Value) -> String {
        value.to_string()
    }

    fn assistant(uuid: &str, content: Value) -> String {
        line(json!({
            "type": "assistant",
            "uuid": uuid,
            "timestamp": "2026-12-16T10:00:00.000Z",
            "sessionId": "s1",
            "cwd": "/work/nit",
            "isSidechain": false,
            "message": {
                "id": "msg_1",
                "model": "claude-opus-5-5",
                "role": "assistant",
                "content": content,
                "usage": {
                    "input_tokens": 2,
                    "output_tokens": 118,
                    "cache_creation_input_tokens": 15898,
                    "cache_read_input_tokens": 26028,
                    "service_tier": "standard",
                },
            },
        }))
    }

    #[test]
    fn what_the_agent_says_is_a_said_step_whole_with_its_first_line_as_subject() {
        let read = Provider::ClaudeCode
            .transcript_line(&assistant(
                "u1",
                json!([{ "type": "text", "text": "\nThe plan:\n1. read\n2. write" }]),
            ))
            .unwrap();
        assert_eq!(read.id.as_deref(), Some("u1"));
        assert_eq!(read.at.as_deref(), Some("2026-12-16T10:00:00.000Z"));
        let [said] = read.steps.as_slice() else {
            panic!("{:?}", read.steps)
        };
        assert_eq!(said.kind, StepKind::Said);
        assert_eq!(said.subject.as_deref(), Some("The plan:"));
        assert_eq!(said.text.as_deref(), Some("\nThe plan:\n1. read\n2. write"));
        assert_eq!(said.session.as_deref(), Some("s1"));
    }

    #[test]
    fn each_message_s_tokens_are_read_with_it() {
        let read = Provider::ClaudeCode
            .transcript_line(&assistant(
                "u1",
                json!([{ "type": "thinking", "thinking": "hm" }]),
            ))
            .unwrap();
        assert!(read.steps.is_empty(), "thinking is not said");
        assert_eq!(
            read.usage,
            Some(Usage {
                message: "msg_1".into(),
                model: Some("claude-opus-5-5".into()),
                input_tokens: 2,
                output_tokens: 118,
                cache_creation_input_tokens: 15898,
                cache_read_input_tokens: 26028,
            })
        );
    }

    #[test]
    fn a_tool_call_starts_from_its_use_and_ends_from_its_result() {
        let started = Provider::ClaudeCode
            .transcript_line(&assistant(
                "u2",
                json!([{
                    "type": "tool_use", "id": "toolu_1", "name": "Edit",
                    "input": { "file_path": "/work/nit/src/a.rs" },
                }]),
            ))
            .unwrap();
        let [call] = started.steps.as_slice() else {
            panic!("{:?}", started.steps)
        };
        assert_eq!(call.kind, StepKind::Tool);
        assert_eq!(call.tool.as_deref(), Some("Edit"));
        assert_eq!(call.subject.as_deref(), Some("src/a.rs"));
        assert_eq!(call.status, Some(StepStatus::Running));
        assert_eq!(call.tool_use_id.as_deref(), Some("toolu_1"));

        let ended = Provider::ClaudeCode
            .transcript_line(&line(json!({
                "type": "user",
                "uuid": "u3",
                "sessionId": "s1",
                "message": { "role": "user", "content": [{
                    "type": "tool_result", "tool_use_id": "toolu_1",
                    "content": "Exit code 1", "is_error": true,
                }]},
            })))
            .unwrap();
        let [end] = ended.steps.as_slice() else {
            panic!("{:?}", ended.steps)
        };
        assert_eq!(end.status, Some(StepStatus::Failed));
        assert_eq!(end.output, Some(json!("Exit code 1")));
        assert_eq!(end.tool_use_id.as_deref(), Some("toolu_1"));
        assert_eq!(ended.usage, None);
    }

    #[test]
    fn prompts_subagents_and_the_harness_s_own_lines_say_nothing() {
        let nothing = |text: String| {
            let read = Provider::ClaudeCode.transcript_line(&text).unwrap();
            assert!(read.steps.is_empty() && read.usage.is_none(), "{text}");
        };
        nothing(line(json!({
            "type": "user", "message": { "role": "user", "content": "fix it" },
        })));
        nothing(line(json!({
            "type": "assistant", "isSidechain": true,
            "message": { "content": [{ "type": "text", "text": "a subagent" }] },
        })));
        nothing(line(
            json!({ "type": "file-history-snapshot", "snapshot": {} }),
        ));
        nothing(line(json!({
            "type": "api-request-blob",
            "message": { "role": "user", "content": [{ "type": "text", "text": "x" }] },
        })));
        nothing(String::new());
    }

    #[test]
    fn a_line_that_is_not_json_or_has_no_content_cannot_be_read() {
        assert!(Provider::ClaudeCode.transcript_line("{\"type\":").is_err());
        assert!(Provider::ClaudeCode
            .transcript_line(&line(json!({ "type": "assistant", "message": {} })))
            .is_err());
    }

    #[test]
    fn a_claude_code_hook_says_where_its_transcript_is_and_antigravity_s_does_not() {
        let hook = json!({ "transcript_path": "/c/projects/x/s1.jsonl" });
        assert_eq!(
            Provider::ClaudeCode.transcript_of(&hook),
            Some("/c/projects/x/s1.jsonl")
        );
        assert_eq!(Provider::Antigravity.transcript_of(&hook), None);
        assert_eq!(
            Provider::Antigravity
                .transcript_line(&assistant("u1", json!([])))
                .unwrap(),
            Transcribed::default()
        );
    }
}
