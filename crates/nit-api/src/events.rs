//! `GET /events` — the daemon's stream of changes, as Server-Sent Events.
//!
//! Each event says what changed, by id, not the whole of it: a client
//! reads again with the procedures it already calls. The stream says
//! *when*, procedures say *what*. It is a route, not a procedure: a
//! transport for notices, as `/mcp` is a transport for procedures. A step
//! is the exception: small and only ever added to, it travels in its
//! event, so following an agent takes no read per tool call.
//!
//! ```text
//! event: worker
//! data: {"worker":"<uuid>","repo":"nit","branch":"alex/x"}
//! ```
//!
//! A client too slow for the stream is sent `lagged`, and reads
//! everything again; so does one that connects, or connects again.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::workers::StepInfo;

/// Where the stream is.
pub const PATH: &str = "/events";

/// A change, as the stream says it: its SSE event's name is the variant
/// (`worker`, `thread`, `step`, `lagged`) and its data the fields.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", content = "data", rename_all = "snake_case")]
pub enum Change {
    /// Something about a worker changed: its state, its phase, what its
    /// agent is doing, its PR. Read again with `worktree_ls`. A worker
    /// that is gone says so too.
    Worker {
        worker: String,
        repo: String,
        branch: String,
    },
    /// A thread changed: its state, a message in it, whether it is read.
    /// `worker` is its worktree's id while it has one.
    Thread {
        thread: String,
        worker: Option<String>,
        repo: String,
        branch: String,
    },
    /// A worker's agent did something, or a tool call of its ended: the
    /// step as it is now, without its input and output, which
    /// `worker_steps` gives. The same `seq` again is the same step.
    Step {
        worker: String,
        repo: String,
        branch: String,
        step: Box<StepInfo>,
    },
    /// Changes were missed: read everything again.
    Lagged {},
}

impl Change {
    /// The name of every event the stream sends: what a browser's
    /// `EventSource` listens for, one by one.
    pub const NAMES: [&'static str; 4] = ["worker", "thread", "step", "lagged"];

    /// The SSE event's name, and its data.
    pub fn to_sse(&self) -> (String, String) {
        let value = serde_json::to_value(self).expect("a change is JSON");
        let name = value["event"].as_str().unwrap_or_default().to_string();
        (name, value["data"].to_string())
    }

    /// The change an SSE event of `name` with `data` says; `None` for one
    /// this client does not know (a newer daemon's), to be passed over.
    pub fn from_sse(name: &str, data: &str) -> Option<Self> {
        let data: Value = serde_json::from_str(data).ok()?;
        serde_json::from_value(serde_json::json!({ "event": name, "data": data })).ok()
    }

    /// The worker it is about, by repo and branch: `None` for `lagged`,
    /// which is about everything.
    pub fn worker(&self) -> Option<(&str, &str)> {
        match self {
            Self::Worker { repo, branch, .. }
            | Self::Thread { repo, branch, .. }
            | Self::Step { repo, branch, .. } => Some((repo, branch)),
            Self::Lagged {} => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_goes_out_as_an_sse_event_and_comes_back_as_itself() {
        let change = Change::Thread {
            thread: "t".into(),
            worker: None,
            repo: "nit".into(),
            branch: "alex/x".into(),
        };
        let (name, data) = change.to_sse();
        assert_eq!(name, "thread");
        assert!(data.contains(r#""thread":"t""#), "{data}");
        assert_eq!(Change::from_sse(&name, &data), Some(change));

        let (name, data) = Change::Lagged {}.to_sse();
        assert_eq!((name.as_str(), data.as_str()), ("lagged", "{}"));
        assert_eq!(Change::from_sse(&name, &data), Some(Change::Lagged {}));
    }

    #[test]
    fn every_change_goes_by_a_name_a_browser_listens_for() {
        let every = [
            Change::Worker {
                worker: "w".into(),
                repo: "nit".into(),
                branch: "main".into(),
            },
            Change::Thread {
                thread: "t".into(),
                worker: Some("w".into()),
                repo: "nit".into(),
                branch: "main".into(),
            },
            Change::Step {
                worker: "w".into(),
                repo: "nit".into(),
                branch: "main".into(),
                step: Box::new(
                    serde_json::from_value(serde_json::json!({
                        "seq": 1, "at": "2026-12-22T10:00:00Z", "kind": "stopped",
                    }))
                    .unwrap(),
                ),
            },
            Change::Lagged {},
        ];
        let names: Vec<String> = every.iter().map(|change| change.to_sse().0).collect();
        assert_eq!(names, Change::NAMES);
    }

    #[test]
    fn an_event_this_client_does_not_know_is_passed_over() {
        assert_eq!(Change::from_sse("weather", r#"{"worker":"w"}"#), None);
    }
}
