//! A server in a test: the real router over a private in-memory database.

#![allow(dead_code)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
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
use nit_core::names::RepoName;
use nit_core::paths::AppPaths;
use nit_server::database::Database;
use nit_server::environment::Environment;
use nit_server::mux::{Memory, Multiplexer};
use nit_server::repos::Repo;
use nit_server::runtime::Service;
use nit_server::server::http;
use nit_server::state::AppState;
use nit_server::tasks::TaskWorker;

/// Where nothing is listening: a test that reaches Linear by mistake
/// fails at once.
const NO_LINEAR: &str = "http://127.0.0.1:9/graphql";
/// Where no GitHub is: a test that wants one starts a stand-in.
const NO_GITHUB: &str = "http://127.0.0.1:9";
/// Where no Telegram is: a test that wants one starts a stand-in.
const NO_TELEGRAM: &str = "http://127.0.0.1:9";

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
    /// The file holding the Linear key it was started with, if any: the
    /// `key_file` of [`Server::profile`].
    key_file: Option<PathBuf>,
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
        Self::build(mux.clone(), mux, NO_LINEAR, None, NO_GITHUB).await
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

    /// A server that takes `url` for Linear's API, with `key` in a file
    /// for [`Server::profile`] to name.
    pub async fn with_linear_key(url: &str, key: Option<&str>) -> Self {
        let server = Self::with_linear_key_idle(url, key).await;
        server.start_tasks();
        server
    }

    /// [`Server::with_linear_key`], with its job workers not started:
    /// a pickup a call queues waits, so the only pickup that runs is the
    /// one the test makes.
    pub async fn with_linear_key_idle(url: &str, key: Option<&str>) -> Self {
        let mux = Arc::new(Memory::default());
        Self::build(mux.clone(), mux, url, key, NO_GITHUB).await
    }

    /// A server that takes `url` for GitHub's API.
    pub async fn with_github(url: &str) -> Self {
        let mux = Arc::new(Memory::default());
        let server = Self::build(mux.clone(), mux, NO_LINEAR, None, url).await;
        server.start_tasks();
        server
    }

    /// A server that takes `linear` for Linear's API, with the key it
    /// accepts, and `github` for GitHub's.
    pub async fn with_linear_and_github(linear: &str, github: &str) -> Self {
        let mux = Arc::new(Memory::default());
        let server = Self::build(mux.clone(), mux, linear, Some(LINEAR_KEY), github).await;
        server.start_tasks();
        server
    }

    /// A server that takes `url` for Telegram's Bot API.
    pub async fn with_telegram(url: &str) -> Self {
        let mux = Arc::new(Memory::default());
        let server = Self::build_with(mux.clone(), mux, NO_LINEAR, None, NO_GITHUB, url).await;
        server.start_tasks();
        server
    }

    /// A server whose sessions go to a real multiplexer.
    pub async fn on(mux: Arc<dyn Multiplexer>) -> Self {
        let server =
            Self::build(mux, Arc::new(Memory::default()), NO_LINEAR, None, NO_GITHUB).await;
        server.start_tasks();
        server
    }

    async fn build(
        mux: Arc<dyn Multiplexer>,
        memory: Arc<Memory>,
        linear_url: &str,
        linear_key: Option<&str>,
        github_url: &str,
    ) -> Self {
        Self::build_with(mux, memory, linear_url, linear_key, github_url, NO_TELEGRAM).await
    }

    async fn build_with(
        mux: Arc<dyn Multiplexer>,
        memory: Arc<Memory>,
        linear_url: &str,
        linear_key: Option<&str>,
        github_url: &str,
        telegram_url: &str,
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
            detached: false,
            mux: None,
            mux_server: None,
            linear_url: linear_url.to_string(),
            github_url: github_url.to_string(),
            github_token: Some("gh-test".to_string()),
            telegram_url: telegram_url.to_string(),
            pickup_interval_secs: 3600,
        };
        let state = AppState::new(db, paths, environment, mux);
        let (stop, _) = watch::channel(());
        let key_file = linear_key.map(|key| {
            let file = root.join("linear-key");
            fs::write(&file, format!("{key}\n")).unwrap();
            fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
            file
        });
        let server = Self {
            router: http::router(state.clone()),
            state,
            mux: memory,
            dir,
            stop,
            key_file,
        };
        // One harness, `agent`, and so one agent of that name. Its
        // settings are the test's own: never the user's. With a key, one
        // Linear profile, in KRO.
        let bin = server.harness("agent", "9.9.9");
        let settings = server.claude_dir();
        let profile = match server.key_file {
            Some(_) => server.profile("KRO"),
            None => String::new(),
        };
        server.agents(&format!(
            "{profile}[harnesses.agent]\nprovider = \"claude-code\"\nbin = \"{bin}\"\n\
             config_dir = \"{settings}\"\n"
        ));
        server
    }

    /// `[profiles.linear]`, in `team`, with the key the server was started
    /// with: the config's one Linear workspace.
    pub fn profile(&self, team: &str) -> String {
        let file = self
            .key_file
            .as_ref()
            .expect("a profile needs the server started with a Linear key");
        format!(
            "[profiles.linear]\nkey_file = \"{}\"\nteam = \"{team}\"\n",
            file.display()
        )
    }

    /// Register the checkout at `path` as `name`, as the daemon does for a
    /// repo the config declares there.
    pub async fn register(&self, name: &str, path: &str) {
        Repo::declare(
            &RepoName::parse(name).unwrap(),
            Path::new(path),
            &self.state.db,
        )
        .await
        .unwrap();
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

    /// The response itself, its body not read: for a stream.
    pub async fn respond(&self, request: Request<Body>) -> Response<Body> {
        self.router.clone().oneshot(request).await.unwrap()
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

/// The stand-in Linear's users: the key's own (Ada), Bob, a bot user
/// with no email, and two people called Sam.
pub fn linear_users() -> Vec<Value> {
    let user = |id: &str, name: &str, email: Value| json!({ "id": id, "name": name, "displayName": name.to_lowercase(), "email": email });
    vec![
        user("u-me", "Ada", json!("ada@example.com")),
        user("u-bob", "Bob", json!("bob@example.com")),
        user("u-bot", "nit-bot", Value::Null),
        user("u-sam1", "Sam", json!("sam@example.com")),
        user("u-sam2", "Sam", json!("sam.two@example.com")),
    ]
}

/// What was asked of the stand-in Linear at `url` when `identifier`
/// was filed: the input to `issueCreate`, with Linear's ids.
pub async fn filed_in_linear(url: &str, identifier: &str) -> Value {
    filed_in(url, LINEAR_KEY, identifier).await
}

/// What was asked of the stand-in Linear at `url`, as `key` sees it, when
/// `identifier` was filed.
pub async fn filed_in(url: &str, key: &str, identifier: &str) -> Value {
    let number: i64 = identifier.rsplit('-').next().unwrap().parse().unwrap();
    let body = json!({
        "query": "query ListIssues",
        "variables": { "filter": { "number": { "eq": number } } },
    });
    let answer: Value = reqwest::Client::new()
        .post(url)
        .header(AUTHORIZATION, key)
        .json(&body)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    answer["data"]["issues"]["nodes"][0]["filed"].clone()
}

/// The key the stand-in Linear accepts.
pub const LINEAR_KEY: &str = "lin_api_good";

/// One Linear workspace, as the stand-in plays it: the key it takes, who
/// that key is, and its teams' keys (the first is where it files).
#[derive(Clone)]
pub struct Workspace {
    pub key: &'static str,
    pub viewer: Value,
    pub teams: Vec<&'static str>,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            key: LINEAR_KEY,
            viewer: json!({ "id": "u-me", "name": "Ada", "email": "ada@example.com" }),
            teams: vec!["KRO"],
        }
    }
}

/// A stand-in for Linear's API, holding these issues and documents (as
/// Linear would answer them). Its URL. It answers `viewer`, `issues` (by
/// number and by kind of state), `documents` (by slug id) and
/// `workflowStates`, changes an issue on `issueUpdate`, adds and takes
/// off what blocks one (a blocker it holds is listed in the state it is
/// in now), and refuses any
/// key but [`LINEAR_KEY`]. Issues are listed by project, where asked.
/// Filing: the team `KRO`, the projects `app` and `web`,
/// the workspace labels `bot` and `docs` (others made on
/// `issueLabelCreate`), the
/// users of [`linear_users`], and `issueCreate` adding an issue it then
/// lists.
pub async fn linear(issues: Value, documents: Value) -> String {
    linear_in(Workspace::default(), issues, documents).await
}

/// [`linear`], as `workspace`.
pub async fn linear_in(workspace: Workspace, issues: Value, documents: Value) -> String {
    let issues = Arc::new(std::sync::Mutex::new(issues.as_array().cloned().unwrap()));
    let labels = Arc::new(std::sync::Mutex::new(vec![
        json!({ "id": "label-bot", "name": "bot", "team": null }),
        json!({ "id": "label-docs", "name": "docs", "team": null }),
    ]));
    let answer = move |headers: axum::http::HeaderMap, axum::Json(body): axum::Json<Value>| {
        let issues = issues.clone();
        let labels = labels.clone();
        let documents = documents.clone();
        let workspace = workspace.clone();
        async move {
            let key = headers.get(AUTHORIZATION).and_then(|v| v.to_str().ok());
            if key != Some(workspace.key) {
                return axum::Json(json!({ "errors": [{ "message": "Authentication required" }] }));
            }
            let query = body["query"].as_str().unwrap_or_default();
            let variables = &body["variables"];
            let filter = &variables["filter"];
            let data = if query.contains("query Viewer") {
                json!({ "viewer": workspace.viewer })
            } else if query.contains("query ListIssues") {
                let number = filter["number"]["eq"].as_i64();
                let kinds = filter["state"]["type"]["in"].as_array().cloned();
                let projects = filter["project"]["name"]["in"].as_array().cloned();
                let nodes: Vec<Value> = issues
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|issue| {
                        let id = issue["identifier"].as_str().unwrap();
                        number.is_none_or(|n| id.ends_with(&format!("-{n}")))
                            && projects
                                .as_ref()
                                .is_none_or(|names| names.contains(&issue["project"]["name"]))
                            && kinds
                                .as_ref()
                                .is_none_or(|kinds| kinds.contains(&issue["state"]["type"]))
                    })
                    .cloned()
                    .collect();
                let all = issues.lock().unwrap().clone();
                let nodes: Vec<Value> = nodes
                    .into_iter()
                    .map(|mut issue| {
                        for relation in issue["inverseRelations"]["nodes"].as_array_mut().unwrap() {
                            let blocker = &relation["issue"]["identifier"];
                            if let Some(now) = all.iter().find(|i| i["identifier"] == *blocker) {
                                relation["issue"]["state"] = now["state"].clone();
                            }
                        }
                        issue
                    })
                    .collect();
                json!({ "issues": { "nodes": nodes } })
            } else if query.contains("query IssueNews") {
                // By team and number, each on its own.
                let named = |of: &Value| {
                    let team = of["team"]["key"]["eq"].as_str().unwrap();
                    format!("{team}-{}", of["number"]["eq"])
                };
                let all = issues.lock().unwrap().clone();
                let wanted = variables["issues"]["or"].as_array().unwrap();
                let nodes: Vec<&Value> = all
                    .iter()
                    .filter(|issue| wanted.iter().any(|of| issue["identifier"] == named(of)))
                    .collect();
                // A test holds an issue's comments on the issue: each on it
                // directly, or on a part of its description.
                let mut comments = Vec::new();
                for of in variables["comments"]["or"].as_array().unwrap() {
                    let after = of["createdAt"]["gt"].as_str().unwrap_or_default();
                    let ways = of["or"].as_array().unwrap();
                    for issue in &all {
                        for comment in issue["comments"].as_array().into_iter().flatten() {
                            let on = if comment["issue"].is_null() {
                                ways[1]["documentContent"]["issue"].clone()
                            } else {
                                ways[0]["issue"].clone()
                            };
                            let here = issue["identifier"] == named(&on);
                            if here && comment["createdAt"].as_str().unwrap() > after {
                                comments.push(comment.clone());
                            }
                        }
                    }
                }
                // Newest first, as Linear has them.
                comments.sort_by_key(|c| std::cmp::Reverse(c["createdAt"].to_string()));
                json!({ "issues": { "nodes": nodes }, "comments": { "nodes": comments } })
            } else if query.contains("query TeamByKey") {
                let key = variables["key"].as_str().unwrap_or_default();
                let found = workspace.teams.contains(&key);
                let id = format!("team-{}", key.to_lowercase());
                json!({ "teams": { "nodes": if found { json!([{ "id": id }]) } else { json!([]) } } })
            } else if query.contains("query ProjectByName") {
                let name = variables["name"].as_str().unwrap_or_default();
                let found = ["app", "web"].contains(&name);
                let id = format!("project-{name}");
                json!({ "projects": { "nodes": if found { json!([{ "id": id }]) } else { json!([]) } } })
            } else if query.contains("query ListLabels") {
                let names: Vec<String> = filter["or"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| f["name"]["eqIgnoreCase"].as_str().unwrap().to_lowercase())
                    .collect();
                let nodes: Vec<Value> = labels
                    .lock()
                    .unwrap()
                    .iter()
                    .filter(|l| names.contains(&l["name"].as_str().unwrap().to_lowercase()))
                    .cloned()
                    .collect();
                json!({ "issueLabels": { "nodes": nodes } })
            } else if query.contains("mutation CreateLabel") {
                let name = variables["name"].as_str().unwrap();
                let made = json!({ "id": format!("label-{name}"), "name": name, "team": { "id": variables["teamId"] } });
                labels.lock().unwrap().push(made);
                json!({ "issueLabelCreate": { "success": true, "issueLabel": { "id": format!("label-{name}") } } })
            } else if query.contains("query FindUser") {
                let who = filter["or"][0]["email"]["eqIgnoreCase"]
                    .as_str()
                    .unwrap_or_default();
                let nodes: Vec<Value> = linear_users()
                    .into_iter()
                    .filter(|user| {
                        ["email", "name", "displayName"].iter().any(|field| {
                            user[field]
                                .as_str()
                                .is_some_and(|is| is.eq_ignore_ascii_case(who))
                        })
                    })
                    .collect();
                json!({ "users": { "nodes": nodes } })
            } else if query.contains("mutation CreateIssue") {
                let input = &variables["input"];
                let mut issues = issues.lock().unwrap();
                let identifier = format!("{}-{}", workspace.teams[0], 100 + issues.len());
                let names: Vec<Value> = input["labelIds"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|id| json!({ "name": id.as_str().unwrap().trim_start_matches("label-") }))
                    .collect();
                let assignee = linear_users()
                    .into_iter()
                    .find(|user| user["id"] == input["assigneeId"])
                    .unwrap_or(Value::Null);
                let mut issue = linear_issue(
                    &identifier,
                    input["title"].as_str().unwrap(),
                    input["description"].as_str().unwrap(),
                );
                issue["labels"] = json!({ "nodes": names });
                issue["priority"] = input["priority"].clone();
                issue["state"] = linear_state(&input["stateId"]);
                issue["assignee"] = assignee;
                issue["inverseRelations"] = json!({ "nodes": [] });
                issue["project"] = match input["projectId"].as_str() {
                    Some(id) => json!({ "name": id.trim_start_matches("project-") }),
                    None => Value::Null,
                };
                issue["filed"] = input.clone();
                issues.push(issue);
                json!({ "issueCreate": { "success": true, "issue": {
                    "id": format!("uuid-{identifier}"),
                    "identifier": identifier,
                    "url": format!("https://linear.app/k/issue/{identifier}"),
                } } })
            } else if query.contains("query ListWorkflowStates") {
                // The team's states, of a type (`eq`) or of several (`in`).
                let nodes: Vec<Value> = linear_states()
                    .into_iter()
                    .filter(|state| {
                        filter["type"]["eq"] == state["type"]
                            || filter["type"]["in"]
                                .as_array()
                                .is_some_and(|types| types.contains(&state["type"]))
                    })
                    .collect();
                json!({ "workflowStates": { "nodes": nodes } })
            } else if query.contains("mutation CreateRelation") {
                let mut issues = issues.lock().unwrap();
                let blocker = issues
                    .iter()
                    .find(|i| i["id"] == variables["issueId"])
                    .map(|i| i["identifier"].clone())
                    .unwrap();
                let blocked = issues
                    .iter_mut()
                    .find(|i| i["id"] == variables["relatedIssueId"])
                    .unwrap();
                let id = format!(
                    "rel-{}-{}",
                    blocker.as_str().unwrap(),
                    blocked["identifier"].as_str().unwrap()
                );
                blocked["inverseRelations"]["nodes"]
                    .as_array_mut()
                    .unwrap()
                    .push(json!({ "id": id, "type": "blocks", "issue": { "identifier": blocker, "state": null } }));
                json!({ "issueRelationCreate": { "success": true } })
            } else if query.contains("mutation DeleteRelation") {
                for issue in issues.lock().unwrap().iter_mut() {
                    issue["inverseRelations"]["nodes"]
                        .as_array_mut()
                        .unwrap()
                        .retain(|relation| relation["id"] != variables["id"]);
                }
                json!({ "issueRelationDelete": { "success": true } })
            } else if query.contains("mutation AddComment") {
                // Not nit's: how a test says something on an issue.
                let mut issues = issues.lock().unwrap();
                let on = &variables["on"];
                let issue = issues.iter_mut().find(|i| i["identifier"] == *on);
                let comments = &mut issue.unwrap()["comments"];
                if comments.is_null() {
                    *comments = json!([]);
                }
                let comments = comments.as_array_mut().unwrap();
                comments.push(variables["comment"].clone());
                json!({ "commentCreate": { "success": true } })
            } else if query.contains("mutation UpdateIssue") {
                let input = &variables["input"];
                for issue in issues.lock().unwrap().iter_mut() {
                    if issue["id"] != variables["issueId"] {
                        continue;
                    }
                    if input.get("stateId").is_some() {
                        issue["state"] = linear_state(&input["stateId"]);
                    }
                    for field in ["title", "description", "priority"] {
                        if let Some(value) = input.get(field) {
                            issue[field] = value.clone();
                        }
                    }
                    if let Some(id) = input.get("assigneeId") {
                        issue["assignee"] = linear_users()
                            .into_iter()
                            .find(|user| user["id"] == *id)
                            .unwrap_or(Value::Null);
                    }
                    let name = |id: &Value| {
                        id.as_str()
                            .unwrap()
                            .trim_start_matches("label-")
                            .to_string()
                    };
                    let mut names: Vec<String> = issue["labels"]["nodes"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|l| l["name"].as_str().unwrap().to_string())
                        .collect();
                    for id in input["removedLabelIds"].as_array().into_iter().flatten() {
                        names.retain(|had| *had != name(id));
                    }
                    for id in input["addedLabelIds"].as_array().into_iter().flatten() {
                        if !names.contains(&name(id)) {
                            names.push(name(id));
                        }
                    }
                    issue["labels"] = json!({ "nodes": names.iter().map(|n| json!({ "name": n })).collect::<Vec<_>>() });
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

/// One URL for Linear that passes each request to the stand-in at the
/// URL `by_key` gives for its key: several workspaces, one API.
pub async fn linear_by_key(by_key: Vec<(&'static str, String)>) -> String {
    let answer = move |headers: axum::http::HeaderMap, axum::Json(body): axum::Json<Value>| {
        let by_key = by_key.clone();
        async move {
            let key = headers
                .get(AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            let Some((_, url)) = by_key.iter().find(|(k, _)| *k == key) else {
                return axum::Json(json!({ "errors": [{ "message": "Authentication required" }] }));
            };
            let answer: Value = reqwest::Client::new()
                .post(url)
                .header(AUTHORIZATION, key)
                .json(&body)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            axum::Json(answer)
        }
    };
    let app = Router::new().route("/graphql", axum::routing::post(answer));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    format!("http://{address}/graphql")
}

/// An issue as Linear answers it.
/// The stand-in team's states, in no particular order: two of the
/// `started` type, In Progress first; none of the `triage` type.
fn linear_states() -> Vec<Value> {
    vec![
        json!({ "id": "state-review", "name": "In Review", "type": "started", "position": 2.0 }),
        json!({ "id": "state-backlog", "name": "Backlog", "type": "backlog", "position": 1.0 }),
        json!({ "id": "state-progress", "name": "In Progress", "type": "started", "position": 1.0 }),
        json!({ "id": "state-todo", "name": "Todo", "type": "unstarted", "position": 1.0 }),
        json!({ "id": "state-done", "name": "Done", "type": "completed", "position": 1.0 }),
        json!({ "id": "state-canceled", "name": "Canceled", "type": "canceled", "position": 1.0 }),
    ]
}

/// The stand-in team's state with this `id`, as an issue has it.
fn linear_state(id: &Value) -> Value {
    let state = linear_states()
        .into_iter()
        .find(|state| state["id"] == *id)
        .unwrap_or_else(|| panic!("the team has no state {id}"));
    json!({ "id": state["id"], "name": state["name"], "type": state["type"] })
}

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
        "state": { "id": "state-todo", "name": "Todo", "type": "unstarted" },
        "project": { "name": "app" },
        "team": { "key": "KRO" },
        "parent": null,
        "labels": { "nodes": [{ "name": "bot" }] },
        "inverseRelations": { "nodes": [
            { "id": format!("rel-KRO-1-{identifier}"), "type": "blocks", "issue": { "identifier": "KRO-1", "state": { "id": "state-done", "name": "Done", "type": "completed" } } }
        ] },
        "documents": { "nodes": [] },
    })
}

/// A stand-in for GitHub's API, holding one PR (as `PrStatus` answers
/// it, with `headRefName`) that tests change as they go. It answers
/// `PrForBranch`, `PrStatus`, the `Reply` and `Resolve` mutations (kept
/// in `posted`, a reply also added to its thread), and a job's log.
#[derive(Clone)]
pub struct GitHub {
    pub url: String,
    pub pr: Arc<std::sync::Mutex<Value>>,
    pub posted: Arc<std::sync::Mutex<Vec<Value>>>,
}

impl GitHub {
    pub async fn start(pr: Value) -> Self {
        let github = Self {
            url: String::new(),
            pr: Arc::new(std::sync::Mutex::new(pr)),
            posted: Arc::new(std::sync::Mutex::new(Vec::new())),
        };
        let (pr, posted) = (github.pr.clone(), github.posted.clone());
        let answer = move |axum::Json(body): axum::Json<Value>| {
            let (pr, posted) = (pr.clone(), posted.clone());
            async move {
                let query = body["query"].as_str().unwrap_or_default();
                let variables = &body["variables"];
                let mut pr = pr.lock().unwrap();
                let data = if query.contains("query PrForBranch") {
                    let nodes = match pr["headRefName"] == variables["branch"] {
                        true => vec![pr.clone()],
                        false => Vec::new(),
                    };
                    json!({ "repository": { "pullRequests": { "nodes": nodes } } })
                } else if query.contains("query PrStatus") {
                    json!({ "repository": { "pullRequest": pr.clone() } })
                } else if query.contains("mutation Reply") {
                    let id = format!("reply-{}", posted.lock().unwrap().len());
                    posted
                        .lock()
                        .unwrap()
                        .push(json!({ "reply": variables.clone() }));
                    for thread in pr["reviewThreads"]["nodes"].as_array_mut().unwrap() {
                        if thread["id"] == variables["thread"] {
                            thread["comments"]["nodes"].as_array_mut().unwrap().push(json!({
                                "id": id, "body": variables["body"],
                                "createdAt": "2026-12-01T10:00:00Z", "author": { "login": "nit-user" },
                            }));
                        }
                    }
                    json!({ "addPullRequestReviewThreadReply": { "comment": { "id": id } } })
                } else if query.contains("mutation Resolve") {
                    posted
                        .lock()
                        .unwrap()
                        .push(json!({ "resolve": variables["thread"] }));
                    for thread in pr["reviewThreads"]["nodes"].as_array_mut().unwrap() {
                        if thread["id"] == variables["thread"] {
                            thread["isResolved"] = json!(true);
                        }
                    }
                    json!({ "resolveReviewThread": { "thread": { "id": variables["thread"] } } })
                } else {
                    return axum::Json(json!({ "errors": [{ "message": "unknown query" }] }));
                };
                axum::Json(json!({ "data": data }))
            }
        };
        let log = || async { "step 1\nstep 2\nerror: test `adds` failed\n" };
        let app = Router::new()
            .route("/graphql", axum::routing::post(answer))
            .route(
                "/repos/{owner}/{name}/actions/jobs/{job}/logs",
                axum::routing::get(log),
            );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            url: format!("http://{address}"),
            ..github
        }
    }

    /// Change the PR as GitHub would.
    pub fn change(&self, with: impl FnOnce(&mut Value)) {
        with(&mut self.pr.lock().unwrap());
    }
}

/// A PR as GitHub's `PrStatus` answers it, for `branch`: open, ready,
/// mergeable, checks passing, no review threads.
pub fn github_pr(branch: &str, number: u64) -> Value {
    json!({
        "number": number,
        "url": format!("https://github.com/k/app/pull/{number}"),
        "isDraft": false,
        "state": "OPEN",
        "mergeable": "MERGEABLE",
        "headRefOid": "abcdef1234567890",
        "headRefName": branch,
        "commits": { "nodes": [{ "commit": { "statusCheckRollup": { "contexts": { "nodes": [
            { "__typename": "CheckRun", "name": "test", "conclusion": "SUCCESS",
              "detailsUrl": "https://github.com/k/app/actions/runs/1/job/7", "databaseId": 7 },
        ] } } } }] },
        "reviewThreads": { "nodes": [] },
    })
}

/// A review thread as GitHub answers it, with its first comment.
pub fn github_thread(id: &str, path: &str, line: u32, login: &str, body: &str) -> Value {
    json!({
        "id": id, "isResolved": false, "isOutdated": false, "path": path, "line": line,
        "comments": { "nodes": [{
            "id": format!("{id}-c1"), "body": body,
            "createdAt": "2026-12-01T09:00:00Z", "author": { "login": login },
        }] },
    })
}

/// A stand-in for Telegram's Bot API, for the bot whose token is
/// [`TELEGRAM_TOKEN`]: it gives what tests say was sent to the bot
/// (`getUpdates`, honouring `offset`), and keeps what the bot said
/// (`sendMessage`) in `said`. Another token is refused, as Telegram
/// does.
#[derive(Clone)]
pub struct Telegram {
    pub url: String,
    updates: Arc<std::sync::Mutex<Vec<Value>>>,
    pub said: Arc<std::sync::Mutex<Vec<Value>>>,
    /// The chats the bot was shown as typing in, once for each time.
    pub typed: Arc<std::sync::Mutex<Vec<i64>>>,
    /// What the next `sendMessage` calls are refused with, in turn.
    failing: Arc<std::sync::Mutex<Vec<i64>>>,
}

pub const TELEGRAM_TOKEN: &str = "123456:test-token";

impl Telegram {
    pub async fn start() -> Self {
        let telegram = Self {
            url: String::new(),
            updates: Arc::default(),
            said: Arc::default(),
            typed: Arc::default(),
            failing: Arc::default(),
        };
        let (updates, said) = (telegram.updates.clone(), telegram.said.clone());
        let (typed, failing) = (telegram.typed.clone(), telegram.failing.clone());
        let answer = move |axum::extract::Path((bot, method)): axum::extract::Path<(
            String,
            String,
        )>,
                           axum::Json(body): axum::Json<Value>| {
            let (updates, said, typed) = (updates.clone(), said.clone(), typed.clone());
            let failing = failing.clone();
            async move {
                if bot != format!("bot{TELEGRAM_TOKEN}") {
                    return axum::Json(
                        json!({ "ok": false, "error_code": 401, "description": "Unauthorized" }),
                    );
                }
                match method.as_str() {
                    "getUpdates" => {
                        let from = body["offset"].as_i64().unwrap_or(0);
                        let mut updates = updates.lock().unwrap();
                        // Asking from an offset confirms what is before it.
                        updates.retain(|update| update["update_id"].as_i64().unwrap() >= from);
                        axum::Json(json!({ "ok": true, "result": updates.clone() }))
                    }
                    "sendChatAction" => {
                        typed
                            .lock()
                            .unwrap()
                            .push(body["chat_id"].as_i64().unwrap());
                        axum::Json(json!({ "ok": true, "result": true }))
                    }
                    "sendMessage" => {
                        let mut failing = failing.lock().unwrap();
                        let code = match failing.is_empty() {
                            true => 0,
                            false => failing.remove(0),
                        };
                        if code != 0 {
                            return axum::Json(
                                json!({ "ok": false, "error_code": code, "description": "no" }),
                            );
                        }
                        let mut said = said.lock().unwrap();
                        said.push(body);
                        // The bot's messages are numbered from 1001.
                        let number = 1000 + said.len();
                        axum::Json(json!({ "ok": true, "result": { "message_id": number } }))
                    }
                    _ => axum::Json(
                        json!({ "ok": false, "error_code": 404, "description": "Not Found" }),
                    ),
                }
            }
        };
        let app = Router::new().route("/{bot}/{method}", axum::routing::post(answer));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self {
            url: format!("http://{address}"),
            ..telegram
        }
    }

    /// `user` sends the bot `text`, in their own chat with it: update
    /// number `id`.
    pub fn sent(&self, id: i64, user: i64, text: &str) {
        self.updates.lock().unwrap().push(json!({
            "update_id": id,
            "message": {
                "message_id": id, "from": { "id": user, "is_bot": false },
                "chat": { "id": user, "type": "private" }, "text": text,
            },
        }));
    }

    /// Refuse the next `sendMessage` calls, one for each of `codes`: a
    /// `0` among them is a call that is taken.
    pub fn fail(&self, codes: &[i64]) {
        self.failing.lock().unwrap().extend(codes);
    }

    /// `user` writes `text` where the bot is, in a group: update `id`.
    pub fn sent_in_a_group(&self, id: i64, user: i64, text: &str) {
        self.updates.lock().unwrap().push(json!({
            "update_id": id,
            "message": {
                "message_id": id, "from": { "id": user, "is_bot": false },
                "chat": { "id": -100, "type": "group" }, "text": text,
            },
        }));
    }

    /// `user` sends the bot `text` as a reply to the message numbered
    /// `to`: update number `id`.
    pub fn replied(&self, id: i64, user: i64, text: &str, to: i64) {
        self.updates.lock().unwrap().push(json!({
            "update_id": id,
            "message": {
                "message_id": id, "from": { "id": user, "is_bot": false },
                "chat": { "id": user, "type": "private" }, "text": text,
                "reply_to_message": { "message_id": to },
            },
        }));
    }

    /// The message each thing the bot said was a reply to, if any.
    pub fn answering(&self) -> Vec<Option<i64>> {
        let said = self.said.lock().unwrap();
        said.iter()
            .map(|m| m["reply_parameters"]["message_id"].as_i64())
            .collect()
    }

    /// Everything the bot said, as `(chat, text)`.
    pub fn said(&self) -> Vec<(i64, String)> {
        let said = self.said.lock().unwrap();
        said.iter()
            .map(|m| {
                (
                    m["chat_id"].as_i64().unwrap(),
                    m["text"].as_str().unwrap().to_string(),
                )
            })
            .collect()
    }
}
