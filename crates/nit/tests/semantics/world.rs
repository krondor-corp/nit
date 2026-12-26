//! A [`World`]: a real daemon (`nit serve`) of its own, a private tmux
//! server for its sessions, a git repo, and the mock agent as the only
//! harness, with nit's hooks installed in its own Claude config dir.
//! Nothing of this user's is read or written.

use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tempfile::TempDir;

use crate::mock_agent::short;

/// How long anything is waited for.
const PATIENCE: Duration = Duration::from_secs(15);

pub struct World {
    _dir: TempDir,
    root: PathBuf,
    nit: PathBuf,
    mux_server: String,
    daemon: Child,
}

/// Wait until `f` gives something.
pub fn eventually<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let start = Instant::now();
    loop {
        if let Some(t) = f() {
            return t;
        }
        if start.elapsed() > PATIENCE {
            panic!("never happened: {what}");
        }
        sleep(Duration::from_millis(50));
    }
}

impl World {
    pub fn new() -> Self {
        let dir = tempfile::Builder::new().prefix("ns").tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let nit = PathBuf::from(env!("CARGO_BIN_EXE_nit"));
        for sub in ["cfg", "data", "cc", "m"] {
            fs::create_dir_all(root.join(sub)).unwrap();
        }
        let mux_server = format!(
            "nit-sem-{}-{}",
            std::process::id(),
            root.file_name().unwrap().to_string_lossy()
        );

        // The harness: this test binary, as the mock agent.
        harness_program(&root, "a");
        fs::write(
            root.join("cfg/config.toml"),
            config(&root, "mock", "a", "cc"),
        )
        .unwrap();

        let repo = root.join("app");
        fs::create_dir_all(repo.join("src")).unwrap();
        fs::write(repo.join("src/lib.rs"), "fn one() {}\nfn two() {}\n").unwrap();
        git(&repo, &["init", "-q", "-b", "main"]);
        git(&repo, &["add", "."]);
        git(&repo, &["commit", "-qm", "first"]);
        git(&repo, &["remote", "add", "origin", APP_ORIGIN]);

        let mut world = Self {
            daemon: Command::new("true").spawn().unwrap(),
            _dir: dir,
            root,
            nit,
            mux_server,
        };
        world.daemon = world
            .command("serve")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        eventually("the daemon answers", || {
            world.try_rpc("server_info", json!({})).ok()
        });
        world.nit(&["config", "agent", "setup"]);
        // The daemon registers the repo the config declares.
        eventually("the repo `app` is registered", || {
            let ls = world.try_rpc("repo_ls", json!({})).ok()?;
            (ls["repos"][0]["name"] == "app").then_some(())
        });
        world
    }

    /// The agent `mock` now runs in another harness, `other`: another
    /// program (flavour `b`) with another config dir, with nit's hooks
    /// installed in it.
    pub fn switch_harness(&self) {
        harness_program(&self.root, "b");
        fs::create_dir_all(self.root.join("cc2")).unwrap();
        fs::write(
            self.root.join("cfg/config.toml"),
            config(&self.root, "other", "b", "cc2"),
        )
        .unwrap();
        self.nit(&["config", "agent", "setup"]);
    }

    /// nit's hooks are taken out of the harness's settings.
    pub fn remove_hooks(&self) {
        fs::remove_file(self.root.join("cc/settings.json")).unwrap();
    }

    /// Another agent, `name`, in the same harness.
    pub fn add_agent(&self, name: &str) {
        let file = self.root.join("cfg/config.toml");
        let mut text = fs::read_to_string(&file).unwrap();
        text.push_str(&format!("[agents.{name}]\nharness = \"mock\"\n"));
        fs::write(file, text).unwrap();
    }

    /// MCP messages through the `nit` server entry installed by `nit
    /// config agent setup` in the harness's config, run with none of
    /// nit's variables in the calling shell (as a session started by
    /// hand would): only the entry's own `env` reaches the daemon.
    pub fn mcp_from_installed_config(&self, messages: &[Value]) -> Vec<Value> {
        let text = fs::read_to_string(self.root.join("cc/.claude.json")).unwrap();
        let config: Value = serde_json::from_str(&text).unwrap();
        let entry = &config["mcpServers"]["nit"];
        let args: Vec<&str> = entry["args"]
            .as_array()
            .unwrap()
            .iter()
            .map(|a| a.as_str().unwrap())
            .collect();
        let mut cmd = Command::new(&self.nit);
        cmd.args(&args)
            .env_remove("NIT_CONFIG_DIR")
            .env_remove("NIT_DATA_DIR")
            .env_remove("NIT_SOCKET")
            .env_remove("NIT_WORKER")
            // Never start the account's own default daemon if the entry
            // failed to bind to this one.
            .env("NIT_NO_AUTOSTART", "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped());
        if let Some(env) = entry["env"].as_object() {
            for (k, v) in env {
                cmd.env(k, v.as_str().unwrap());
            }
        }
        let mut child = cmd.spawn().unwrap();
        {
            let mut stdin = child.stdin.take().unwrap();
            for message in messages {
                writeln!(stdin, "{message}").unwrap();
            }
        }
        let out = child.wait_with_output().unwrap();
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// MCP messages through `nit mcp serve` run outside any worker's
    /// session, as a Claude you started yourself would: the answers.
    pub fn mcp_outside_a_worker(&self, messages: &[Value]) -> Vec<Value> {
        let mut child = self
            .command("mcp")
            .arg("serve")
            .env_remove("NIT_WORKER")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        {
            let mut stdin = child.stdin.take().unwrap();
            for message in messages {
                writeln!(stdin, "{message}").unwrap();
            }
        }
        let out = child.wait_with_output().unwrap();
        String::from_utf8_lossy(&out.stdout)
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    /// A `nit` command in this world, as a session's hooks would run it:
    /// the built `nit` first on the PATH.
    fn command(&self, first: &str) -> Command {
        let mut cmd = Command::new(&self.nit);
        let path = format!(
            "{}:{}",
            self.nit.parent().unwrap().display(),
            env::var("PATH").unwrap_or_default()
        );
        cmd.arg(first)
            .env_remove("TMUX")
            .env_remove("NIT_WORKER")
            .env_remove("NIT_NO_AUTOSTART")
            .env("PATH", path)
            .env("NIT_CONFIG_DIR", self.root.join("cfg"))
            .env("NIT_DATA_DIR", self.root.join("data"))
            .env("NIT_SOCKET", self.socket())
            .env("NIT_MUX", "tmux")
            .env("NIT_MUX_SERVER", &self.mux_server)
            .env("CLAUDE_CONFIG_DIR", self.root.join("cc"))
            .current_dir(&self.root);
        cmd
    }

    /// Run `nit ARGS`, which must succeed: its stdout.
    pub fn nit(&self, args: &[&str]) -> String {
        let out = self.command(args[0]).args(&args[1..]).output().unwrap();
        assert!(
            out.status.success(),
            "nit {args:?}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).to_string()
    }

    /// Start `nit ARGS`, which runs until stopped, with its stdout piped.
    pub fn start(&self, args: &[&str]) -> Child {
        self.command(args[0])
            .args(&args[1..])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap()
    }

    pub fn socket(&self) -> PathBuf {
        self.root.join("s")
    }

    /// One procedure call over `/rpc`, as the TUI or CLI makes it.
    pub fn try_rpc(&self, method: &str, params: Value) -> Result<Value, String> {
        let body =
            json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }).to_string();
        let mut stream = UnixStream::connect(self.socket()).map_err(|e| e.to_string())?;
        write!(
            stream,
            "POST /rpc HTTP/1.1\r\nHost: nit\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .map_err(|e| e.to_string())?;
        let mut answer = String::new();
        stream
            .read_to_string(&mut answer)
            .map_err(|e| e.to_string())?;
        let (_, body) = answer.split_once("\r\n\r\n").ok_or("no body")?;
        let envelope: Value = serde_json::from_str(body).map_err(|e| format!("{e}: {body}"))?;
        if !envelope["error"].is_null() {
            return Err(envelope["error"]["message"]
                .as_str()
                .unwrap_or("?")
                .to_string());
        }
        Ok(envelope["result"].clone())
    }

    pub fn rpc(&self, method: &str, params: Value) -> Value {
        self.try_rpc(method, params)
            .unwrap_or_else(|e| panic!("{method}: {e}"))
    }

    /// Spawn a worker on `branch`, told `prompt`: its agent, once it is
    /// listening.
    pub fn spawn(&self, branch: &str, prompt: &str) -> Agent {
        let worker = self.rpc(
            "worker_spawn",
            json!({ "repo": "app", "branch": branch, "prompt": prompt }),
        );
        let id = worker["id"].as_str().unwrap().to_string();
        let agent = self.agent(&id);
        agent.look();
        agent
    }

    pub fn agent(&self, worker: &str) -> Agent {
        Agent {
            worker: worker.to_string(),
            socket: self.root.join("m").join(short(worker)),
        }
    }

    pub fn worker(&self, id: &str) -> Value {
        let listed = self.rpc("worktree_ls", json!({ "agents": true }));
        listed["worktrees"]
            .as_array()
            .unwrap()
            .iter()
            .find(|w| w["id"] == id)
            .cloned()
            .unwrap_or_else(|| panic!("no worker {id}: {listed}"))
    }

    /// Wait for the worker's activity to be `activity`.
    pub fn activity_is(&self, agent: &Agent, activity: &str) {
        eventually(&format!("{} is {activity}", agent.worker), || {
            (self.worker(&agent.worker)["activity"] == activity).then_some(())
        });
    }

    pub fn thread(&self, id: &str) -> Value {
        self.rpc("thread_get", json!({ "thread": id }))
    }

    /// You comment on the worker: the thread's id.
    pub fn comment(&self, agent: &Agent, body: &str) -> String {
        let branch = self.worker(&agent.worker)["branch"]
            .as_str()
            .unwrap()
            .to_string();
        let thread = self.rpc(
            "thread_comment",
            json!({ "repo": "app", "branch": branch, "body": body }),
        );
        thread["id"].as_str().unwrap().to_string()
    }

    /// Where everything of this world is.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The repo's own checkout, where nit never works.
    pub fn main_checkout(&self) -> PathBuf {
        self.root.join("app")
    }

    /// A worktree of the repo made by hand, outside it (`git worktree
    /// add`), on a new branch `branch`; `None` for a detached HEAD.
    pub fn worktree_by_hand(&self, name: &str, branch: Option<&str>) -> PathBuf {
        let path = self.root.join(name);
        let path_text = path.display().to_string();
        match branch {
            Some(branch) => git(
                &self.main_checkout(),
                &["worktree", "add", "-q", "-b", branch, &path_text],
            ),
            None => git(
                &self.main_checkout(),
                &["worktree", "add", "-q", "--detach", &path_text],
            ),
        }
        path
    }

    /// A session had by hand in `cwd`, under the harness's config dir, as
    /// Claude keeps one: its transcript, of one prompt.
    pub fn session_by_hand(&self, cwd: &Path, id: &str, prompt: &str) -> PathBuf {
        self.session_by_hand_in("cc", cwd, id, prompt)
    }

    /// A session had by hand in `cwd` under the config dir `cc` of this
    /// world: its transcript, of one prompt, written as Claude writes one
    /// and read back as the mock agent does.
    pub fn session_by_hand_in(&self, cc: &str, cwd: &Path, id: &str, prompt: &str) -> PathBuf {
        let named: String = cwd
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
            .collect();
        let dir = self.root.join(cc).join("projects").join(named);
        fs::create_dir_all(&dir).unwrap();
        let line = json!({
            "type": "user",
            "message": { "role": "user", "content": prompt },
            "via": "start",
            "text": prompt,
        });
        let file = dir.join(format!("{id}.jsonl"));
        fs::write(&file, format!("{line}\n")).unwrap();
        file
    }

    /// A program named `name` started in `cwd`, as a person's own agent
    /// would be: a script, waiting until killed.
    pub fn program_in(&self, name: &str, cwd: &Path) -> Child {
        let bin = self.root.join("bin");
        fs::create_dir_all(&bin).unwrap();
        let program = bin.join(name);
        fs::write(&program, "#!/bin/sh\nwhile :; do sleep 1; done\n").unwrap();
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
        Command::new(&program).current_dir(cwd).spawn().unwrap()
    }

    /// Another git repo, not registered with nit: one of its worktrees.
    pub fn unregistered_worktree(&self) -> PathBuf {
        let other = self.root.join("other");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("a"), "a").unwrap();
        git(&other, &["init", "-q", "-b", "main"]);
        git(&other, &["add", "."]);
        git(&other, &["commit", "-qm", "first"]);
        let path = self.root.join("other-feat");
        git(
            &other,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                "feat",
                &path.display().to_string(),
            ],
        );
        path
    }

    pub fn worktree(&self, agent: &Agent) -> PathBuf {
        PathBuf::from(self.worker(&agent.worker)["path"].as_str().unwrap())
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = self.daemon.kill();
        let _ = self.daemon.wait();
        let _ = Command::new("tmux")
            .args(["-L", &self.mux_server, "kill-server"])
            .env_remove("TMUX")
            .stderr(Stdio::null())
            .status();
        // tmux can leave its socket file behind: it is where tmux puts
        // a named server's, for this user.
        let uid = fs::metadata(&self.root)
            .map(|m| m.uid())
            .unwrap_or_default();
        let tmp = env::var("TMUX_TMPDIR").unwrap_or_else(|_| "/tmp".to_string());
        let _ = fs::remove_file(format!("{tmp}/tmux-{uid}/{}", self.mux_server));
    }
}

/// A worker's mock agent, as the test tells it what to do.
pub struct Agent {
    pub worker: String,
    socket: PathBuf,
}

impl Agent {
    fn ask(&self, request: Value) -> Result<Value, String> {
        let mut stream = eventually("the agent is listening", || {
            UnixStream::connect(&self.socket).ok()
        });
        writeln!(stream, "{request}").map_err(|e| e.to_string())?;
        let mut line = String::new();
        BufReader::new(stream)
            .read_line(&mut line)
            .map_err(|e| e.to_string())?;
        let answer: Value = serde_json::from_str(&line).map_err(|e| format!("{e}: {line}"))?;
        match answer.get("err") {
            Some(e) => Err(e.as_str().unwrap_or("?").to_string()),
            None => Ok(answer["ok"].clone()),
        }
    }

    /// Everything about it: prompts, hooks run, args, environment.
    pub fn look(&self) -> Value {
        self.ask(json!({ "op": "look" })).unwrap()
    }

    pub fn prompts(&self) -> Vec<Value> {
        self.look()["prompts"]
            .as_array()
            .cloned()
            .unwrap_or_default()
    }

    /// Wait for its `n`th prompt (from 1).
    pub fn prompt(&self, n: usize) -> Value {
        eventually(&format!("prompt {n}"), || {
            self.prompts().get(n - 1).cloned()
        })
    }

    /// It stops: the reason a Stop hook gave to carry on, if any.
    pub fn stop(&self) -> Option<String> {
        self.ask(json!({ "op": "stop" }))
            .unwrap()
            .as_str()
            .map(str::to_string)
    }

    pub fn notify(&self, kind: &str) {
        self.ask(json!({ "op": "notify", "kind": kind })).unwrap();
    }

    pub fn tools(&self) -> Vec<String> {
        let listed = self.ask(json!({ "op": "tools" })).unwrap();
        listed["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_string())
            .collect()
    }

    /// A tool call through its MCP server: the result's JSON.
    pub fn call(&self, tool: &str, args: Value) -> Result<Value, String> {
        let result = self.ask(json!({ "op": "call", "tool": tool, "args": args }))?;
        let text = result["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        if result["isError"] == true {
            return Err(text);
        }
        Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
    }

    pub fn sh(&self, command: &str) -> String {
        self.try_sh(command).unwrap()
    }

    /// A shell command one of its subagents runs.
    pub fn subagent_sh(&self, subagent: &str, command: &str) {
        self.ask(json!({ "op": "sh", "subagent": subagent, "command": command }))
            .unwrap();
    }

    /// One of its subagents stops on a permission prompt.
    pub fn subagent_asks(&self, subagent: &str) {
        self.ask(json!({ "op": "subagent_asks", "subagent": subagent }))
            .unwrap();
    }

    /// A shell command that may fail: what it printed, or its error.
    pub fn try_sh(&self, command: &str) -> Result<String, String> {
        self.ask(json!({ "op": "sh", "command": command }))
            .map(|out| out.as_str().unwrap_or_default().to_string())
    }

    /// It exits, ending its session.
    pub fn exit(&self) {
        self.ask(json!({ "op": "exit" })).unwrap();
        eventually("the agent is gone", || {
            (!self.socket.exists()).then_some(())
        });
    }
}

/// The program a harness of flavour `flavor` runs: this test binary, as
/// the mock agent, saying which flavour it is.
fn harness_program(root: &Path, flavor: &str) -> PathBuf {
    let path = root.join(format!("agent-{flavor}"));
    fs::write(
        &path,
        format!(
            "#!/bin/sh\nNIT_MOCK_AGENT=1 MOCK_FLAVOR={flavor} MOCK_DIR='{}' exec '{}' \"$@\"\n",
            root.join("m").display(),
            env::current_exe().unwrap().display()
        ),
    )
    .unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path
}

/// A config whose one agent, `mock`, runs in `harness`: flavour
/// `flavor`'s program, config dir `cc`.
/// The config: the harness `harness` (program `flavor`, config dir `cc`),
/// the agent `mock` in it, and the repo `app` at `root/app`.
fn config(root: &Path, harness: &str, flavor: &str, cc: &str) -> String {
    format!(
        "default = \"mock\"\n[harnesses.{harness}]\nprovider = \"claude-code\"\n\
         bin = \"{}\"\nconfig_dir = \"{}\"\n[agents.mock]\nharness = \"{harness}\"\n\
         [repos.app]\norigin = \"{APP_ORIGIN}\"\npath = \"{}\"\n",
        root.join(format!("agent-{flavor}")).display(),
        root.join(cc).display(),
        root.join("app").display()
    )
}

/// Where the repo `app` is a checkout of.
const APP_ORIGIN: &str = "https://example.com/test/app";

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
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
        .status()
        .unwrap()
        .success();
    assert!(ok, "git {args:?}");
}
