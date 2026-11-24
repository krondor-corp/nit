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
use chrono::Utc;
use http_body_util::BodyExt;
use serde_json::{json, Value};
use tempfile::TempDir;
use tokio::time::sleep;
use tower::ServiceExt;

use nit_server::admin;
use nit_server::db::Database;
use nit_server::mux::{Memory, Multiplexer};
use nit_server::server::http;
use nit_server::state::{AppState, Place};

pub struct Server {
    pub state: AppState,
    /// The multiplexer the server was given, when it is the remembering
    /// one: what was started and typed.
    pub mux: Arc<Memory>,
    /// The server's data directory, and room for a test's repos.
    pub dir: TempDir,
    router: Router,
    /// The same server as its own socket serves it.
    local: Router,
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
        let mux = Arc::new(Memory::default());
        Self::with_mux(mux.clone(), mux).await
    }

    /// A server whose sessions go to a real multiplexer.
    pub async fn on(mux: Arc<dyn Multiplexer>) -> Self {
        Self::with_mux(mux, Arc::new(Memory::default())).await
    }

    async fn with_mux(mux: Arc<dyn Multiplexer>, memory: Arc<Memory>) -> Self {
        let db = Database::in_memory().await.unwrap();
        let dir = TempDir::new().unwrap();
        let data = dir.path().canonicalize().unwrap().join("data");
        let place = Place {
            socket: data.join("nit.sock"),
            data_dir: data,
            listen_address: None,
            agents_file: dir.path().join("agents.toml"),
            started_at: Utc::now(),
        };
        let state = AppState::new(db, place, mux);
        let server = Self {
            router: http::router(state.clone()),
            local: http::local_router(state.clone()),
            state,
            mux: memory,
            dir,
        };
        // One harness, `agent`, and so one agent of that name. Its
        // settings are the test's own: never the account's.
        let bin = server.harness("agent", "9.9.9");
        let settings = server.claude_dir();
        server.agents(&format!(
            "[harnesses.agent]\nprovider = \"claude-code\"\nbin = \"{bin}\"\n\
             config_dir = \"{settings}\"\n"
        ));
        server
    }

    /// A stand-in for a harness's program, under the test's directory,
    /// that says it is `version`. Its path. Run as an agent, it writes
    /// what it was told to `started` and what it is typed to `typed`.
    pub fn harness(&self, name: &str, version: &str) -> String {
        let path = self.dir.path().canonicalize().unwrap().join(name);
        let script = format!(
            "#!/bin/sh\n\
             if [ \"$1\" = --version ]; then echo \"{version} (Stand-in Code)\"; exit 0; fi\n\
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

    /// Replace the machine's `agents.toml`.
    pub fn agents(&self, text: &str) {
        fs::write(&self.state.place.agents_file, text).unwrap();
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
    pub async fn ok(&self, key: &str, method: &str, params: Value) -> Value {
        let reply = self.rpc("/rpc", key, method, params).await.json();
        assert!(reply["error"].is_null(), "{method} failed: {reply}");
        reply["result"].clone()
    }

    /// The error message of a call that must fail.
    pub async fn refused(&self, key: &str, method: &str, params: Value) -> String {
        let reply = self.rpc("/rpc", key, method, params).await.json();
        reply["error"]["message"]
            .as_str()
            .unwrap_or_else(|| panic!("{method} did not fail: {reply}"))
            .to_string()
    }

    /// The worker on `branch`, once its setup has finished one way or
    /// the other.
    pub async fn settled(&self, key: &str, repo: &str, branch: &str) -> Value {
        for _ in 0..400 {
            let listed = self.ok(key, "worktree_ls", json!({ "repo": repo })).await;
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

    /// A key called `name`, minted as the account would. The token.
    pub async fn key(&self, name: &str) -> String {
        let (_, token) = admin::create_key(&self.state.db, name).await.unwrap();
        token
    }

    pub async fn send(&self, request: Request<Body>) -> Reply {
        Self::answer(self.router.clone(), request).await
    }

    /// One JSON-RPC call over the daemon's own socket, as the account
    /// makes it: with no key.
    pub async fn local(&self, method: &str, params: Value) -> Value {
        let body = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
        let request = Request::post("/rpc")
            .header(CONTENT_TYPE, "application/json")
            .body(Body::from(body.to_string()))
            .unwrap();
        Self::answer(self.local.clone(), request).await.json()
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

    /// One JSON-RPC call to `path` with a bearer key.
    pub async fn rpc(&self, path: &str, key: &str, method: &str, params: Value) -> Reply {
        self.post(
            path,
            json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }),
            &[(AUTHORIZATION.as_str(), &format!("Bearer {key}"))],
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
