//! `GET /events`: a client listening hears what changed, by id, once it
//! is committed, and reads it again with the procedures it already calls.

mod common;

use std::time::Duration;

use axum::body::Body;
use axum::http::header::CONTENT_TYPE;
use axum::http::Request;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tokio::time::timeout;

use common::Server;
use nit_server::worktrees::Worktree;

/// How long a change may take to be heard.
const WITHIN: Duration = Duration::from_secs(5);

/// One client's stream of changes.
struct Stream {
    body: Body,
    /// What has come and not been read as an event yet.
    pending: String,
}

impl Stream {
    async fn open(server: &Server) -> Self {
        let response = server
            .respond(Request::get("/events").body(Body::empty()).unwrap())
            .await;
        assert_eq!(response.status(), 200);
        let kind = response.headers()[CONTENT_TYPE].to_str().unwrap();
        assert_eq!(kind, "text/event-stream");
        Self {
            body: response.into_body(),
            pending: String::new(),
        }
    }

    /// The next event: its name and data. Comments (keep-alives) are
    /// passed over. `None` when the stream ends.
    async fn next(&mut self) -> Option<(String, Value)> {
        loop {
            if let Some(end) = self.pending.find("\n\n") {
                let block: String = self.pending.drain(..end + 2).collect();
                let (mut name, mut data) = (None, None);
                for line in block.lines() {
                    if let Some(value) = line.strip_prefix("event: ") {
                        name = Some(value.to_string());
                    } else if let Some(value) = line.strip_prefix("data: ") {
                        data = Some(serde_json::from_str(value).unwrap());
                    }
                }
                if let (Some(name), Some(data)) = (name, data) {
                    return Some((name, data));
                }
                continue;
            }
            let frame = timeout(WITHIN, self.body.frame())
                .await
                .expect("an event within the time")?
                .unwrap();
            if let Ok(bytes) = frame.into_data() {
                self.pending.push_str(&String::from_utf8_lossy(&bytes));
            }
        }
    }

    /// Events until one named `name` for which `wanted` holds: its data.
    async fn until(&mut self, name: &str, wanted: impl Fn(&Value) -> bool) -> Value {
        loop {
            let (heard, data) = self.next().await.expect("the stream ended");
            if heard == name && wanted(&data) {
                return data;
            }
        }
    }
}

async fn with_repo() -> Server {
    let server = Server::new().await;
    let path = server.git_repo("app");
    server.register("app", &path).await;
    server
}

#[tokio::test]
async fn a_client_that_starts_listening_is_first_told_to_read_everything() {
    let server = Server::new().await;
    let mut stream = Stream::open(&server).await;
    assert_eq!(stream.next().await, Some(("lagged".into(), json!({}))));
}

#[tokio::test]
async fn a_worker_spawned_is_heard_of_by_its_id_repo_and_branch_until_it_runs() {
    let server = with_repo().await;
    let mut stream = Stream::open(&server).await;
    server
        .ok("worker_spawn", json!({ "repo": "app", "branch": "a" }))
        .await;
    let heard = stream.until("worker", |_| true).await;
    assert_eq!(
        (heard["repo"].as_str(), heard["branch"].as_str()),
        (Some("app"), Some("a"))
    );

    // Its setup goes on in a job: each step is heard, and what is read
    // on hearing the last is the worker running.
    let worker = server.settled("app", "a").await;
    assert_eq!(heard["worker"], worker["id"]);
    assert_eq!(worker["state"], "running");
}

#[tokio::test]
async fn what_an_agent_reports_and_what_is_said_in_a_thread_are_heard() {
    let server = with_repo().await;
    server
        .ok("worker_spawn", json!({ "repo": "app", "branch": "a" }))
        .await;
    let worker = server.settled("app", "a").await;
    let mut stream = Stream::open(&server).await;

    server
        .ok(
            "worker_report",
            json!({ "worker": worker["id"], "activity": "working" }),
        )
        .await;
    stream
        .until("worker", |w| w["worker"] == worker["id"])
        .await;

    let thread = server
        .ok(
            "thread_comment",
            json!({ "repo": "app", "branch": "a", "body": "and the tests?" }),
        )
        .await;
    let heard = stream
        .until("thread", |t| t["thread"] == thread["id"])
        .await;
    assert_eq!(heard["worker"], worker["id"]);
    assert_eq!(
        (heard["repo"].as_str(), heard["branch"].as_str()),
        (Some("app"), Some("a"))
    );
}

#[tokio::test]
async fn a_tool_call_is_heard_as_it_starts_and_as_it_ends_without_what_it_was_given() {
    let server = with_repo().await;
    server
        .ok("worker_spawn", json!({ "repo": "app", "branch": "a" }))
        .await;
    let worker = server.settled("app", "a").await;
    let mut stream = Stream::open(&server).await;
    let mut seqs = Vec::new();
    for status in ["running", "ok"] {
        server
            .ok(
                "worker_report",
                json!({ "worker": worker["id"], "activity": "working", "step": {
                    "kind": "tool", "tool": "Bash", "subject": "ls", "status": status,
                    "input": { "command": "ls" }, "output": { "stdout": "a" },
                    "tool_use_id": "toolu_1",
                } }),
            )
            .await;
        let heard = stream
            .until("step", |s| s["step"]["status"] == status)
            .await;
        assert_eq!(heard["worker"], worker["id"]);
        assert_eq!(heard["branch"], "a");
        assert_eq!(heard["step"]["subject"], "ls");
        assert!(heard["step"].get("input").is_none(), "{heard}");
        assert!(heard["step"].get("output").is_none(), "{heard}");
        seqs.push(heard["step"]["seq"].clone());
    }
    assert_eq!(seqs[0], seqs[1], "one call, one step");
}

#[tokio::test]
async fn a_session_that_ends_is_heard_of_without_anyone_reading() {
    let server = with_repo().await;
    server
        .ok("worker_spawn", json!({ "repo": "app", "branch": "a" }))
        .await;
    let worker = server.settled("app", "a").await;
    let mut stream = Stream::open(&server).await;

    server.mux.end(worker["session"].as_str().unwrap());
    // What the daemon's timer does.
    Worktree::observe_running(server.state.mux.as_ref(), &server.state.db)
        .await
        .unwrap();
    stream
        .until("worker", |w| w["worker"] == worker["id"])
        .await;
    let found = Worktree::find_by_id(
        worker["id"].as_str().unwrap().parse().unwrap(),
        &server.state.db,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(found.state().as_str(), "exited");
}

#[tokio::test]
async fn a_stream_ends_when_the_daemon_stops() {
    let server = Server::new().await;
    let mut stream = Stream::open(&server).await;
    stream.next().await;
    server.state.db.changes().close();
    assert_eq!(stream.next().await, None);
}
