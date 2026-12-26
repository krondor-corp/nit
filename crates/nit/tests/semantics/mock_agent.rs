//! The mock agent: what a worker's session runs in place of Claude Code.
//!
//! It is this test binary, run with `NIT_MOCK_AGENT` set. It does what
//! nit relies on Claude Code doing, through the same doors:
//!
//! - it runs the hooks in `$CLAUDE_CONFIG_DIR/settings.json` (what
//!   `nit config agent setup` installed) at the moments Claude would:
//!   UserPromptSubmit on a prompt, PreToolUse before a tool and
//!   PostToolUse (PostToolUseFailure, if it failed) after it, Stop when
//!   it stops (and carries on with the reason when a Stop hook blocks),
//!   and PermissionRequest then Notification on a permission prompt; a
//!   subagent's tool calls and prompts run them too, with its `agent_id`,
//!   which the Notification leaves out;
//! - it starts the MCP server its `--mcp-config` names and makes tool
//!   calls through it;
//! - a line typed into its session is a prompt;
//! - it keeps its session as Claude does: started under `--session-id`,
//!   written once it has been told something, under its config dir and
//!   its directory's name; `--resume` continues it, and only from there
//!   (else it fails, as Claude does); a `--session-id` already written is
//!   refused.
//!
//! What it decides is the test's: it does nothing on its own, and is
//! told what to do over a unix socket ([`crate::world::Agent`]).

use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixListener;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

use serde_json::{json, Value};

/// Flags of Claude Code's that take a value.
const VALUED: &[&str] = &[
    "--append-system-prompt",
    "--mcp-config",
    "--model",
    "--settings",
    "--permission-mode",
    "--session-id",
    "--resume",
];

struct Mcp {
    _child: Child,
    to: ChildStdin,
    from: BufReader<ChildStdout>,
    next: u64,
}

impl Mcp {
    fn start(config: &Value) -> Result<Self, String> {
        let server = config["mcpServers"]
            .as_object()
            .and_then(|servers| servers.values().next())
            .ok_or_else(|| format!("no MCP server in {config}"))?;
        let command = server["command"].as_str().ok_or("no command")?;
        let args: Vec<&str> = server["args"]
            .as_array()
            .map(|a| a.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let mut child = Command::new(command)
            .args(args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| format!("could not start {command}: {e}"))?;
        let mut mcp = Self {
            to: child.stdin.take().unwrap(),
            from: BufReader::new(child.stdout.take().unwrap()),
            _child: child,
            next: 0,
        };
        mcp.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "mock-agent", "version": "0" },
            }),
        )?;
        mcp.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }))?;
        Ok(mcp)
    }

    fn send(&mut self, message: &Value) -> Result<(), String> {
        writeln!(self.to, "{message}").map_err(|e| e.to_string())?;
        self.to.flush().map_err(|e| e.to_string())
    }

    fn request(&mut self, method: &str, params: Value) -> Result<Value, String> {
        self.next += 1;
        let id = self.next;
        self.send(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))?;
        loop {
            let mut line = String::new();
            if self.from.read_line(&mut line).map_err(|e| e.to_string())? == 0 {
                return Err("the MCP server went away".into());
            }
            let answer: Value = serde_json::from_str(&line).map_err(|e| format!("{e}: {line}"))?;
            if answer["id"] == json!(id) {
                if !answer["error"].is_null() {
                    return Err(answer["error"].to_string());
                }
                return Ok(answer["result"].clone());
            }
        }
    }
}

#[derive(Default)]
struct State {
    /// Every prompt it was given: `{via, text}`, via `start`, `typed` or
    /// `stop` (a Stop hook's reason to carry on).
    prompts: Vec<Value>,
    system_prompt: Option<String>,
    mcp_config: Option<Value>,
    args: Vec<String>,
    /// Every hook it ran: `{event, said}`.
    hooks: Vec<Value>,
    session: Option<String>,
    resumed: bool,
    /// Tool calls made: what the next one's id is made from.
    calls: u64,
}

/// Where Claude keeps session `id` for the directory it runs in.
fn session_file(id: &str) -> PathBuf {
    let cwd = env::current_dir().unwrap_or_default();
    let named: String = cwd
        .to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    PathBuf::from(env::var("CLAUDE_CONFIG_DIR").unwrap_or_default())
        .join("projects")
        .join(named)
        .join(format!("{id}.jsonl"))
}

/// Record a prompt in the session, as Claude writes its transcript.
fn remember(state: &State, prompt: &Value) {
    let Some(id) = &state.session else { return };
    let file = session_file(id);
    let _ = fs::create_dir_all(file.parent().unwrap());
    let mut old = fs::read_to_string(&file).unwrap_or_default();
    old.push_str(&format!("{prompt}\n"));
    let _ = fs::write(file, old);
}

pub fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version") => {
            println!("9.9.9 (Mock Code)");
            return;
        }
        Some("mcp") => return mcp_command(&args[1..]),
        _ => {}
    }
    let state = Arc::new(Mutex::new(State {
        args: args.clone(),
        ..State::default()
    }));
    let mut prompt = None;
    let mut words = args.iter().peekable();
    while let Some(word) = words.next() {
        if word == "--" {
            prompt = words.last().cloned();
            break;
        }
        // Claude's --mcp-config takes every value up to the next flag, as
        // config files or JSON: what follows it unflagged is not a prompt.
        if word == "--mcp-config" {
            let mut configs = Vec::new();
            while let Some(value) = words.next_if(|w| !w.starts_with('-')) {
                configs.push(value.clone());
            }
            let parsed: Vec<Value> = configs
                .iter()
                .map(|c| serde_json::from_str(c))
                .collect::<Result<_, _>>()
                .unwrap_or_else(|_| {
                    eprintln!("Error: Invalid MCP configuration: {configs:?}");
                    std::process::exit(1);
                });
            state.lock().unwrap().mcp_config = parsed.into_iter().next();
            continue;
        }
        if VALUED.contains(&word.as_str()) {
            let value = words.next().cloned().unwrap_or_default();
            let mut s = state.lock().unwrap();
            match word.as_str() {
                "--append-system-prompt" => s.system_prompt = Some(value),
                "--mcp-config" => s.mcp_config = serde_json::from_str(&value).ok(),
                "--session-id" => s.session = Some(value),
                "--resume" => {
                    s.session = Some(value);
                    s.resumed = true;
                }
                _ => {}
            }
        } else if !word.starts_with("--") {
            prompt = Some(word.clone());
        }
    }

    {
        let mut s = state.lock().unwrap();
        if let Some(id) = s.session.clone() {
            let file = session_file(&id);
            match (s.resumed, fs::read_to_string(&file)) {
                (true, Ok(transcript)) => {
                    s.prompts = transcript
                        .lines()
                        .filter_map(|line| serde_json::from_str(line).ok())
                        .collect();
                }
                (true, Err(_)) => {
                    eprintln!("No conversation found with session ID: {id}");
                    std::process::exit(1);
                }
                (false, Ok(_)) => {
                    eprintln!("Error: Session ID {id} is already in use.");
                    std::process::exit(1);
                }
                (false, Err(_)) => {}
            }
        }
    }

    let worker = env::var("NIT_WORKER").unwrap_or_default();
    let dir = PathBuf::from(env::var("MOCK_DIR").expect("MOCK_DIR"));
    let socket = dir.join(short(&worker));
    let _ = fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).expect("the mock agent's socket");
    println!("mock agent for {worker}, listening");

    if let Some(prompt) = prompt {
        let via = if state.lock().unwrap().resumed {
            "resume"
        } else {
            "start"
        };
        submit(&state, via, &prompt);
    }

    // What is typed into the session: each line a prompt.
    let typed = state.clone();
    thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { return };
            if !line.trim().is_empty() {
                submit(&typed, "typed", &line);
            }
        }
    });

    let mut mcp: Option<Mcp> = None;
    for stream in listener.incoming() {
        let Ok(mut stream) = stream else { continue };
        let mut line = String::new();
        if BufReader::new(&mut stream).read_line(&mut line).is_err() {
            continue;
        }
        let request: Value = serde_json::from_str(&line).unwrap_or(json!({}));
        let (answer, exit) = act(&state, &mut mcp, &request);
        let _ = writeln!(stream, "{answer}");
        drop(stream);
        if exit {
            let _ = fs::remove_file(&socket);
            std::process::exit(0);
        }
    }
}

/// The socket's name for a worker: short, so the path fits.
pub fn short(worker: &str) -> String {
    worker.chars().take(8).collect()
}

/// A prompt is submitted: recorded, and UserPromptSubmit runs.
fn submit(state: &Arc<Mutex<State>>, via: &str, text: &str) {
    {
        let mut s = state.lock().unwrap();
        let prompt = json!({ "via": via, "text": text });
        remember(&s, &prompt);
        s.prompts.push(prompt);
    }
    hooks(state, "UserPromptSubmit", None, json!({ "prompt": text }));
}

/// Run the hooks for `event` whose matcher takes `matched`: what each
/// printed.
fn hooks(
    state: &Arc<Mutex<State>>,
    event: &str,
    matched: Option<&str>,
    extra: Value,
) -> Vec<String> {
    let dir = env::var("CLAUDE_CONFIG_DIR").unwrap_or_default();
    let settings: Value = fs::read_to_string(PathBuf::from(&dir).join("settings.json"))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or(json!({}));
    let session = state.lock().unwrap().session.clone();
    let mut input = json!({
        "session_id": session,
        "hook_event_name": event,
        "cwd": env::current_dir().unwrap_or_default(),
    });
    if let (Some(input), Some(extra)) = (input.as_object_mut(), extra.as_object()) {
        input.extend(extra.clone());
    }
    let mut said = Vec::new();
    for group in settings["hooks"][event]
        .as_array()
        .cloned()
        .unwrap_or_default()
    {
        let takes = match group["matcher"].as_str() {
            None | Some("") | Some("*") => true,
            Some(matcher) => matched.is_some_and(|m| matcher.split('|').any(|alt| alt == m)),
        };
        if !takes {
            continue;
        }
        for hook in group["hooks"].as_array().cloned().unwrap_or_default() {
            let Some(command) = hook["command"].as_str() else {
                continue;
            };
            let child = Command::new("sh")
                .args(["-c", command])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn();
            let Ok(mut child) = child else { continue };
            let _ = child
                .stdin
                .take()
                .unwrap()
                .write_all(input.to_string().as_bytes());
            let mut out = String::new();
            let _ = child.stdout.take().unwrap().read_to_string(&mut out);
            let _ = child.wait();
            said.push(out);
        }
    }
    state
        .lock()
        .unwrap()
        .hooks
        .push(json!({ "event": event, "said": said }));
    said
}

/// A tool call, as Claude makes one: PreToolUse, the tool, then
/// PostToolUse with its result or PostToolUseFailure with its error.
fn tool_call<T>(
    state: &Arc<Mutex<State>>,
    subagent: Option<&str>,
    tool: &str,
    input: Value,
    run: impl FnOnce() -> Result<T, String>,
    response: impl Fn(&T) -> Value,
) -> Result<T, String> {
    let id = {
        let mut s = state.lock().unwrap();
        s.calls += 1;
        format!("toolu_{}", s.calls)
    };
    let mut call = json!({ "tool_name": tool, "tool_input": input, "tool_use_id": id });
    if let Some(subagent) = subagent {
        call["agent_id"] = json!(subagent);
        call["agent_type"] = json!("general-purpose");
    }
    hooks(state, "PreToolUse", Some(tool), call.clone());
    let result = run();
    let mut ended = call;
    match &result {
        Ok(done) => {
            ended["tool_response"] = response(done);
            hooks(state, "PostToolUse", Some(tool), ended);
        }
        Err(error) => {
            ended["error"] = json!(error);
            ended["is_interrupt"] = json!(false);
            hooks(state, "PostToolUseFailure", Some(tool), ended);
        }
    }
    result
}

/// Do what the test says. The answer, and whether to exit after it.
fn act(state: &Arc<Mutex<State>>, mcp: &mut Option<Mcp>, request: &Value) -> (Value, bool) {
    let ok = |v: Value| (json!({ "ok": v }), false);
    let err = |e: String| (json!({ "err": e }), false);
    match request["op"].as_str().unwrap_or_default() {
        "look" => {
            let s = state.lock().unwrap();
            ok(json!({
                "pid": std::process::id(),
                "prompts": s.prompts,
                "system_prompt": s.system_prompt,
                "mcp_config": s.mcp_config,
                "args": s.args,
                "hooks": s.hooks,
                "session": s.session,
                "resumed": s.resumed,
                "flavor": env::var("MOCK_FLAVOR").ok(),
                "cwd": env::current_dir().unwrap_or_default(),
                "env": {
                    "NIT_WORKER": env::var("NIT_WORKER").ok(),
                    "NIT_SOCKET": env::var("NIT_SOCKET").ok(),
                    "CLAUDE_CONFIG_DIR": env::var("CLAUDE_CONFIG_DIR").ok(),
                },
            }))
        }
        // Stop, as Claude does at the end of a turn: a Stop hook that
        // blocks keeps it going, its reason the next thing it acts on.
        "stop" => {
            let said = hooks(state, "Stop", None, json!({ "stop_hook_active": false }));
            let reason = said.iter().find_map(|out| {
                let v: Value = serde_json::from_str(out.trim()).ok()?;
                (v["decision"] == "block").then(|| v["reason"].as_str().unwrap_or("").to_string())
            });
            if let Some(reason) = &reason {
                let mut s = state.lock().unwrap();
                let prompt = json!({ "via": "stop", "text": reason });
                remember(&s, &prompt);
                s.prompts.push(prompt);
            }
            ok(json!(reason))
        }
        "notify" => {
            let kind = request["kind"].as_str().unwrap_or("permission_prompt");
            hooks(
                state,
                "Notification",
                Some(kind),
                json!({ "notification_type": kind, "message": "?" }),
            );
            ok(Value::Null)
        }
        "tools" | "call" => {
            if mcp.is_none() {
                let config = state.lock().unwrap().mcp_config.clone();
                let Some(config) = config else {
                    return err("started with no --mcp-config".into());
                };
                match Mcp::start(&config) {
                    Ok(started) => *mcp = Some(started),
                    Err(e) => return err(e),
                }
            }
            let client = mcp.as_mut().unwrap();
            let answer = if request["op"] == "tools" {
                client.request("tools/list", json!({}))
            } else {
                let name = request["tool"].as_str().unwrap_or_default();
                tool_call(
                    state,
                    None,
                    &format!("mcp__nit__{name}"),
                    request["args"].clone(),
                    || {
                        client.request(
                            "tools/call",
                            json!({ "name": name, "arguments": request["args"] }),
                        )
                    },
                    |answer| answer["content"].clone(),
                )
            };
            match answer {
                Ok(v) => ok(v),
                Err(e) => err(e),
            }
        }
        // A permission prompt opens, for a subagent's tool call.
        "subagent_asks" => {
            hooks(
                state,
                "PermissionRequest",
                Some("Bash"),
                json!({
                    "agent_id": request["subagent"],
                    "agent_type": "general-purpose",
                    "tool_name": "Bash",
                    "tool_input": { "command": "true" },
                }),
            );
            hooks(
                state,
                "Notification",
                Some("permission_prompt"),
                json!({ "notification_type": "permission_prompt", "message": "?" }),
            );
            ok(Value::Null)
        }
        // A shell command in its worktree, as its Bash tool would, or a
        // subagent's.
        "sh" => {
            let command = request["command"].as_str().unwrap_or("true");
            let ran = tool_call(
                state,
                request["subagent"].as_str(),
                "Bash",
                json!({ "command": command }),
                || {
                    let out = Command::new("sh")
                        .args(["-c", command])
                        .output()
                        .map_err(|e| e.to_string())?;
                    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
                    match out.status.success() {
                        true => Ok(stdout),
                        false => Err(String::from_utf8_lossy(&out.stderr).to_string()),
                    }
                },
                |stdout| json!({ "stdout": stdout, "stderr": "", "interrupted": false }),
            );
            match ran {
                Ok(stdout) => ok(json!(stdout)),
                Err(e) => err(e),
            }
        }
        "exit" => (json!({ "ok": null }), true),
        other => err(format!("no such op: {other}")),
    }
}

/// `claude mcp …`, as `nit config agent setup` runs it: one server, in
/// `$CLAUDE_CONFIG_DIR/.claude.json`.
fn mcp_command(args: &[String]) {
    let dir = PathBuf::from(env::var("CLAUDE_CONFIG_DIR").unwrap_or_default());
    let file = dir.join(".claude.json");
    match args.first().map(String::as_str) {
        Some("add-json") => {
            let rest: Vec<&String> = args[1..]
                .iter()
                .filter(|a| !a.starts_with("--") && *a != "user")
                .collect();
            if let [name, server, ..] = rest.as_slice() {
                let server: Value = serde_json::from_str(server).unwrap_or(Value::Null);
                let _ = fs::write(
                    file,
                    json!({ "mcpServers": { name.as_str(): server } }).to_string(),
                );
            }
        }
        Some("remove") => {
            let _ = fs::remove_file(file);
        }
        _ => {}
    }
}
