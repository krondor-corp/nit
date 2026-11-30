//! A server in a test: the real router over a private in-memory database.

#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::header::{
    AUTHORIZATION, CONTENT_SECURITY_POLICY, CONTENT_TYPE, LOCATION, WWW_AUTHENTICATE,
};
use axum::http::{Request, Response, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::sync::watch;
use tokio::time::sleep;
use tower::ServiceExt;

use nit_api::workers::WORKER_HEADER;
use nit_core::config::{Config, Hooks};
use nit_core::paths::AppPaths;
use nit_server::database::Database;
use nit_server::environment::Environment;
use nit_server::mux::{Memory, Multiplexer};
use nit_server::runtime::Service;
use nit_server::server::http;
use nit_server::state::AppState;
use nit_server::tasks::TaskWorker;

/// Where nothing is listening: a test that reaches Linear by mistake
/// fails at once.
const NO_LINEAR: &str = "http://127.0.0.1:9/graphql";

pub struct Server {
    pub state: AppState,
    /// The multiplexer the server was given, when it is the remembering
    /// one: what was started and typed.
    pub mux: Arc<Memory>,
    /// The server's data directory, and room for a test's repos.
    pub dir: TempDir,
    router: Router,
    /// Dropped with the server, which stops its job workers.
    stop: watch::Sender<()>,
}

/// What came back: the status, the headers that matter, the body.
pub struct Reply {
    pub status: StatusCode,
    pub location: Option<String>,
    pub www_authenticate: Option<String>,
    pub content_type: Option<String>,
    pub content_security_policy: Option<String>,
    pub body: String,
}

impl Reply {
    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or_else(|e| panic!("not json ({e}): {}", self.body))
    }
}

impl Server {
    pub async fn new() -> Self {
        Self::with_linear_key(NO_LINEAR, None).await
    }

    /// A server whose job workers have not started: what is queued
    /// waits, as it would for a daemon that is not running.
    pub async fn without_tasks() -> Self {
        let mux = Arc::new(Memory::default());
        Self::build(mux.clone(), mux, NO_LINEAR, None).await
    }

    /// Start the job workers, as the daemon does. The scheduler is not
    /// started: pickup happens when a test asks for it.
    pub fn start_tasks(&self) {
        tokio::spawn(TaskWorker::run(self.state.clone(), self.stop.subscribe()));
    }

    /// A server that takes `url` for Linear's API, with the key it
    /// accepts.
    pub async fn with_linear(url: &str) -> Self {
        Self::with_linear_key(url, Some(LINEAR_KEY)).await
    }

    /// A server that takes `url` for Linear's API, started with `key`.
    pub async fn with_linear_key(url: &str, key: Option<&str>) -> Self {
        let mux = Arc::new(Memory::default());
        let server = Self::build(mux.clone(), mux, url, key).await;
        server.start_tasks();
        server
    }

    /// A server whose sessions go to a real multiplexer.
    pub async fn on(mux: Arc<dyn Multiplexer>) -> Self {
        let server = Self::build(mux, Arc::new(Memory::default()), NO_LINEAR, None).await;
        server.start_tasks();
        server
    }

    async fn build(
        mux: Arc<dyn Multiplexer>,
        memory: Arc<Memory>,
        linear_url: &str,
        linear_key: Option<&str>,
    ) -> Self {
        let dir = TempDir::new().unwrap();
        // The real path: macOS's temporary directory is behind a link.
        let root = dir.path().canonicalize().unwrap();
        let paths = AppPaths::under(&root.join("config"), &root.join("data"));
        paths.ensure().unwrap();
        // A file, as the daemon's is: the job workers and the procedures
        // each hold connections to it.
        let db = Database::open(&paths.database()).await.unwrap();
        let environment = Environment {
            mux: "memory".to_string(),
            mux_server: None,
            linear_url: linear_url.to_string(),
            pickup_interval_secs: 3600,
            linear_key: linear_key.map(str::to_string),
        };
        let state = AppState::new(db, paths, environment, mux);
        let (stop, _) = watch::channel(());
        let server = Self {
            router: http::router(state.clone()),
            state,
            mux: memory,
            dir,
            stop,
        };
        // One harness, `agent`, and so one agent of that name. Its
        // settings are the test's own: never the user's.
        let bin = server.harness("agent", "9.9.9");
        let settings = server.claude_dir();
        server.agents(&format!(
            "[harnesses.agent]\nprovider = \"claude-code\"\nbin = \"{bin}\"\n\
             config_dir = \"{settings}\"\n"
        ));
        server
    }

    /// A stand-in for a harness's program, under the test's directory,
    /// that says it is `version`, and installs and removes an MCP server
    /// as Claude Code does (one, in `$CLAUDE_CONFIG_DIR/.claude.json`). Its path. Run as an agent, it writes
    /// what it was told to `started` and what it is typed to `typed`.
    pub fn harness(&self, name: &str, version: &str) -> String {
        let path = self.dir.path().canonicalize().unwrap().join(name);
        let script = format!(
            "#!/bin/sh\n\
             if [ \"$1\" = --version ]; then echo \"{version} (Stand-in Code)\"; exit 0; fi\n\
             if [ \"$1\" = mcp ]; then case \"$2\" in\n\
               add-json) printf '{{\"mcpServers\":{{\"%s\":%s}}}}' \"$5\" \"$6\" > \"$CLAUDE_CONFIG_DIR/.claude.json\";;\n\
               remove) rm -f \"$CLAUDE_CONFIG_DIR/.claude.json\";;\n\
             esac; exit 0; fi\n\
             for prompt; do :; done\n\
             echo \"$NIT_WORKER $prompt\" > started\n\
             read line; echo \"$line\" > typed; sleep 30\n"
        );
        fs::write(&path, script).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
        path.to_string_lossy().to_string()
    }

    /// A harness config directory under the test's directory.
    pub fn claude_dir(&self) -> String {
        let path = self.dir.path().canonicalize().unwrap().join("claude");
        path.to_string_lossy().to_string()
    }

    /// Replace the user's `config.toml`, and install nit's hooks in each
    /// of its harnesses' settings, as `nit config agent setup` would: a
    /// worker starts only with them. Every harness must have a config
    /// directory under the test's own, never the user's.
    pub fn agents(&self, text: &str) {
        let file = self.state.paths.config_file();
        fs::write(&file, text).unwrap();
        let Ok(config) = Config::load_from(&file) else {
            return; // A test of a broken config.
        };
        let mine = self.dir.path().canonicalize().unwrap();
        for (name, harness) in config.harnesses() {
            let mut hooks = Hooks::load(harness).unwrap();
            assert!(
                hooks.path().starts_with(&mine),
                "harness `{name}`'s settings are not the test's: {}",
                hooks.path().display()
            );
            hooks.install().unwrap();
            hooks.save().unwrap();
        }
    }

    /// A git repository with one commit, under the test's directory. Its
    /// path.
    pub fn git_repo(&self, name: &str) -> String {
        let path = self.dir.path().canonicalize().unwrap().join(name);
        fs::create_dir_all(&path).unwrap();
        git(&path, &["init", "--quiet", "--initial-branch=main"]);
        fs::write(path.join("README.md"), "hello\n").unwrap();
        git(&path, &["add", "."]);
        git(&path, &["commit", "--quiet", "-m", "first"]);
        path.to_string_lossy().to_string()
    }

    /// The result of a call that must succeed.
    pub async fn ok(&self, method: &str, params: Value) -> Value {
        let reply = self.call(method, params).await;
        assert!(reply["error"].is_null(), "{method} failed: {reply}");
        reply["result"].clone()
    }

    /// The error message of a call that must fail.
    pub async fn refused(&self, method: &str, params: Value) -> String {
        let reply = self.call(method, params).await;
        reply["error"]["message"]
            .as_str()
            .unwrap_or_else(|| panic!("{method} did not fail: {reply}"))
            .to_string()
    }

    /// The worker on `branch`, once its setup has finished one way or
    /// the other.
    pub async fn settled(&self, repo: &str, branch: &str) -> Value {
        for _ in 0..400 {
            let listed = self.ok("worktree_ls", json!({ "repo": repo })).await;
            let worker = listed["worktrees"]
                .as_array()
                .unwrap()
                .iter()
                .find(|w| w["branch"] == branch)
                .unwrap_or_else(|| panic!("no worker on {branch}: {listed}"))
                .clone();
            if worker["state"] != "starting" {
                return worker;
            }
            sleep(Duration::from_millis(25)).await;
        }
        panic!("the worker on {branch} never finished starting");
    }

    pub async fn send(&self, request: Request<Body>) -> Reply {
        Self::answer(self.router.clone(), request).await
    }

    /// One procedure call over `/rpc`: the whole reply, result or error.
    pub async fn call(&self, method: &str, params: Value) -> Value {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let request = Request::post("/rpc")
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        Self::answer(self.router.clone(), request).await.json()
    }

    async fn answer(router: Router, request: Request<Body>) -> Reply {
        let response: Response<_> = router.oneshot(request).await.unwrap();
        let status = response.status();
        let header = |name| {
            response
                .headers()
                .get(name)
                .and_then(|v| v.to_str().ok())
                .map(str::to_string)
        };
        let location = header(LOCATION);
        let www_authenticate = header(WWW_AUTHENTICATE);
        let content_type = header(CONTENT_TYPE);
        let content_security_policy = header(CONTENT_SECURITY_POLICY);
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        Reply {
            status,
            location,
            www_authenticate,
            content_type,
            content_security_policy,
            body: String::from_utf8_lossy(&bytes).to_string(),
        }
    }

    /// A plain GET.
    pub async fn get(&self, path: &str) -> Reply {
        self.send(Request::get(path).body(Body::empty()).unwrap())
            .await
    }

    /// A program posting JSON, with whatever headers it sends.
    pub async fn post(&self, path: &str, body: Value, headers: &[(&str, &str)]) -> Reply {
        let mut request = Request::post(path).header(CONTENT_TYPE, "application/json");
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        self.send(request.body(Body::from(body.to_string())).unwrap())
            .await
    }

    /// A tool call by the agent of `worker`, through `/mcp` with its
    /// worker header, as the MCP bridge in its session makes it: what the
    /// tool gave back, or what it refused with.
    pub async fn as_agent(&self, worker: &str, tool: &str, args: Value) -> Result<Value, String> {
        let call = json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": tool, "arguments": args },
        });
        let reply = self
            .post("/mcp", call, &[(WORKER_HEADER, worker)])
            .await
            .json();
        if let Some(message) = reply["error"]["message"].as_str() {
            return Err(message.to_string());
        }
        let result = &reply["result"];
        let text = result["content"][0]["text"].as_str().unwrap_or_default();
        match result["isError"] == true {
            true => Err(text.to_string()),
            false => Ok(serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {reply}"))),
        }
    }

    /// One JSON-RPC call to `path`.
    pub async fn rpc(&self, path: &str, method: &str, params: Value) -> Reply {
        self.post(
            path,
            json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }),
            &[],
        )
        .await
    }
}

/// Run git in `dir` as a fixed author, whatever the machine's config.
pub fn git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .current_dir(dir)
        .args([
            "-c",
            "user.name=nit test",
            "-c",
            "user.email=test@nit.invalid",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// The key the stand-in Linear accepts.
pub const LINEAR_KEY: &str = "lin_api_good";

/// A stand-in for Linear's API, holding these issues and documents (as
/// Linear would answer them). Its URL. It answers `viewer`, `issues` (by
/// number and by kind of state), `documents` (by slug id) and
/// `workflowStates`, moves an issue on `issueUpdate`, and refuses any
/// key but [`LINEAR_KEY`].
pub async fn linear(issues: Value, documents: Value) -> String {
    let issues = Arc::new(std::sync::Mutex::new(issues.as_array().cloned().unwrap()));
    let answer = move |headers: axum::http::HeaderMap, axum::Json(body): axum::Json<Value>| {
        let issues = issues.clone();
        let documents = documents.clone();
        async move {
            let key = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
            if key != Some(LINEAR_KEY) {
                return axum::Json(json!({ "errors": [{ "message": "Authentication required" }] }));
            }
            let query = body["query"].as_str().unwrap_or_default();
            let variables = &body["variables"];
            let filter = &variables["filter"];
            let data = if query.contains("query Viewer") {
                json!({ "viewer": { "id": "u-me", "name": "Ada", "email": "ada@example.com" } })
            } else if query.contains("query ListIssues") {
                let number = filter["number"]["eq"].as_i64();
                let kinds = filter["state"]["type"]["in"].as_array().cloned();
                let nodes: Vec<Value> = issues
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|issue| {
                        let id = issue["identifier"].as_str().unwrap();
                        number.is_none_or(|n| id.ends_with(&format!("-{n}")))
                            && kinds
                                .as_ref()
                                .is_none_or(|kinds| kinds.contains(&issue["state"]["type"]))
                    })
                    .cloned()
                    .collect();
                json!({ "issues": { "nodes": nodes } })
            } else if query.contains("query ListWorkflowStates") {
                json!({ "workflowStates": { "nodes": [
                    { "id": "state-review", "name": "In Review", "type": "started", "position": 2.0 },
                    { "id": "state-progress", "name": "In Progress", "type": "started", "position": 1.0 },
                ] } })
            } else if query.contains("mutation UpdateIssueStatus") {
                let state = match variables["stateId"].as_str() {
                    Some("state-progress") => json!({ "name": "In Progress", "type": "started" }),
                    other => json!({ "name": other, "type": "started" }),
                };
                for issue in issues.lock().unwrap().iter_mut() {
                    if issue["id"] == variables["issueId"] {
                        issue["state"] = state.clone();
                    }
                }
                json!({ "issueUpdate": { "success": true } })
            } else {
                let wanted = filter["slugId"]["in"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                let nodes: Vec<Value> = documents
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|document| wanted.contains(&document["slugId"]))
                    .cloned()
                    .collect();
                json!({ "documents": { "nodes": nodes } })
            };
            axum::Json(json!({ "data": data }))
        }
    };
    let app = Router::new().route("/graphql", axum::routing::post(answer));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{address}/graphql")
}

/// An issue as Linear answers it.
pub fn linear_issue(identifier: &str, title: &str, description: &str) -> Value {
    json!({
        "id": format!("uuid-{identifier}"),
        "identifier": identifier,
        "title": title,
        "description": description,
        "url": format!("https://linear.app/k/issue/{identifier}"),
        "priority": 2,
        "sortOrder": 0.0,
        "assignee": null,
        "branchName": format!("feature/{}-work", identifier.to_lowercase()),
        "state": { "name": "Todo", "type": "unstarted" },
        "project": { "name": "app" },
        "team": { "key": "KRO" },
        "parent": null,
        "labels": { "nodes": [{ "name": "bot" }] },
        "inverseRelations": { "nodes": [
            { "type": "blocks", "issue": { "identifier": "KRO-1", "state": { "name": "Done", "type": "completed" } } }
        ] },
        "documents": { "nodes": [] },
    })
}
