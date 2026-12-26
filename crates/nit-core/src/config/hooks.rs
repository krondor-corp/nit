//! [`Hooks`] — nit's hooks in a harness's own settings: how a worker's session tells
//! the daemon what its agent is doing.
//!
//! The hooks are installed once per harness and run in every session of
//! it; outside a nit worker's session (`NIT_WORKER` unset) they do
//! nothing, without even starting `nit`. What a hook does comes from the
//! `nit` on the PATH each time, so upgrading nit upgrades the hooks.
//!
//! Claude Code keeps its hooks in its settings file, by event, among a
//! person's own; Antigravity keeps them in `hooks.json`, by name, and
//! nit's are the ones named `nit`.

use std::env;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::harness::{gemini_config, Harness, Provider};

/// The worker a session belongs to. Set by the daemon in every session
/// it starts.
pub const WORKER_ENV: &str = "NIT_WORKER";

/// What a hook can report, as the word `nit hook` takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reported {
    /// Its session started: the harness is told the system prompt, if it
    /// is one told by its hook.
    Started,
    Working,
    Idle,
    Waiting,
    /// Did something that changes nothing of what it is doing: its step
    /// is recorded, and that is all.
    Step,
}

impl Reported {
    pub fn word(self) -> &'static str {
        match self {
            Reported::Started => "started",
            Reported::Working => "working",
            Reported::Idle => "idle",
            Reported::Waiting => "waiting",
            Reported::Step => "step",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum HooksError {
    #[error("could not find {provider}'s settings: set {set}")]
    NoSettingsDir {
        provider: &'static str,
        set: &'static str,
    },
    #[error("{path}: {error}")]
    Io { path: PathBuf, error: io::Error },
    #[error("{path} is not JSON nit can edit ({msg}); it was left as it is")]
    Unreadable { path: PathBuf, msg: String },
    #[error(
        "nit's hooks are {installed} in {path}: a worker can't report without them. \
         Run `nit config agent setup`"
    )]
    NotCurrent {
        path: PathBuf,
        installed: &'static str,
    },
}

/// Seconds an agent waits for a hook before going on without it.
const TIMEOUT_SECS: u64 = 5;
/// What every command nit installs contains, and nothing else's does.
const MARKER: &str = "nit hook ";

/// One hook nit installs: on `event` (narrowed by `matcher`), report
/// `reported`.
struct Hook {
    event: &'static str,
    matcher: Option<&'static str>,
    reported: Reported,
}

/// NOTE(canonical): the whole of what nit asks Claude Code to tell it.
/// Each also gives the daemon its step (`Provider::step_of`): a tool call
/// is recorded as it starts, and the same step finished as it ends.
/// Claude Code runs them for its subagents too, saying which
/// (`Provider::subagent_of`): a subagent's report is of itself, and only
/// its waiting on a person is the worker's.
const HOOKS: &[Hook] = &[
    Hook {
        event: "UserPromptSubmit",
        matcher: None,
        reported: Reported::Working,
    },
    // The tool waits for this hook: `nit hook` gives up fast on a slow
    // daemon, and the daemon logs how long each report took.
    Hook {
        event: "PreToolUse",
        matcher: None,
        reported: Reported::Working,
    },
    // A turn that was waiting on a permission prompt is working again
    // once a tool has run.
    Hook {
        event: "PostToolUse",
        matcher: None,
        reported: Reported::Working,
    },
    Hook {
        event: "PostToolUseFailure",
        matcher: None,
        reported: Reported::Working,
    },
    Hook {
        event: "Stop",
        matcher: None,
        reported: Reported::Idle,
    },
    // A subagent has finished, so it has no permission prompt open: one
    // refused its last tool call says so no other way.
    Hook {
        event: "SubagentStop",
        matcher: None,
        reported: Reported::Working,
    },
    // As a permission prompt opens, and whose it is. The notification of
    // it doesn't say whose, and comes seconds later: a message typed in
    // between would answer the prompt.
    Hook {
        event: "PermissionRequest",
        matcher: None,
        reported: Reported::Waiting,
    },
    Hook {
        event: "Notification",
        matcher: Some("permission_prompt|elicitation_dialog"),
        reported: Reported::Waiting,
    },
    // Compacting happens in a turn or between them: it is a step, and
    // says nothing of whether the agent is working.
    Hook {
        event: "PreCompact",
        matcher: None,
        reported: Reported::Step,
    },
];

/// Whether nit's hooks are in a settings file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installed {
    /// All of them, as this nit would write them.
    Current,
    /// Some of them, or as another nit wrote them.
    Outdated,
    Missing,
}

/// The name nit's hooks have in Antigravity's `hooks.json`.
const ANTIGRAVITY_NAME: &str = "nit";

/// The whole of what nit asks Antigravity to tell it. It has no hook
/// for waiting on a person: its workers are started so that they never
/// do (`Provider::worker_words`).
const ANTIGRAVITY_HOOKS: &[(&str, Reported)] = &[
    ("SessionStart", Reported::Started),
    ("PreInvocation", Reported::Working),
    ("Stop", Reported::Idle),
];

/// A harness's settings file, read, with nit's hooks in it or not.
#[derive(Debug, Clone)]
pub struct Hooks {
    provider: Provider,
    path: PathBuf,
    settings: Value,
}

impl Hooks {
    /// The settings of `harness`, as they are on disk now. A file that
    /// isn't there is empty settings.
    pub fn load(harness: &Harness) -> Result<Self, HooksError> {
        let path = Self::path_of(harness)?;
        let settings = match fs::read_to_string(&path) {
            Ok(text) if text.trim().is_empty() => json!({}),
            Ok(text) => serde_json::from_str(&text).map_err(|e| HooksError::Unreadable {
                path: path.clone(),
                msg: e.to_string(),
            })?,
            Err(e) if e.kind() == ErrorKind::NotFound => json!({}),
            Err(error) => return Err(HooksError::Io { path, error }),
        };
        Ok(Self {
            provider: harness.provider(),
            path,
            settings,
        })
    }

    /// The file a harness keeps its settings in: where nit's hooks go.
    pub fn path_of(harness: &Harness) -> Result<PathBuf, HooksError> {
        match harness.provider() {
            Provider::ClaudeCode => match harness.config_dir() {
                Some(dir) => Ok(settings_in(dir)),
                None => settings_path().ok_or(HooksError::NoSettingsDir {
                    provider: Provider::ClaudeCode.title(),
                    set: "CLAUDE_CONFIG_DIR or HOME",
                }),
            },
            Provider::Antigravity => {
                gemini_config()
                    .map(|dir| dir.join("hooks.json"))
                    .ok_or(HooksError::NoSettingsDir {
                        provider: Provider::Antigravity.title(),
                        set: "HOME",
                    })
            }
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// That nit's hooks are in `harness`'s settings as this nit writes
    /// them: no worker starts without them, since it could not say what
    /// its agent is doing nor be held at a stop.
    pub fn require_current(harness: &Harness) -> Result<(), HooksError> {
        let hooks = Self::load(harness)?;
        match hooks.installed() {
            Installed::Current => Ok(()),
            other => Err(HooksError::NotCurrent {
                path: hooks.path,
                installed: other.word(),
            }),
        }
    }

    /// Whether nit's hooks are in these settings.
    pub fn installed(&self) -> Installed {
        match self.provider {
            Provider::ClaudeCode => Self::installed_in(&self.settings),
            Provider::Antigravity => match self.settings.get(ANTIGRAVITY_NAME) {
                None => Installed::Missing,
                Some(ours) if *ours == antigravity_hooks() => Installed::Current,
                Some(_) => Installed::Outdated,
            },
        }
    }

    /// Put nit's hooks in, replacing any an older nit wrote. Everything
    /// else is left as it was. Whether anything changed.
    pub fn install(&mut self) -> Result<bool, HooksError> {
        let before = self.settings.clone();
        let (installed, shape) = match self.provider {
            Provider::ClaudeCode => (
                Self::install_into(&mut self.settings),
                "its `hooks` is not a table of events",
            ),
            Provider::Antigravity => (
                self.settings.as_object_mut().map(|hooks| {
                    drop(hooks.insert(ANTIGRAVITY_NAME.to_string(), antigravity_hooks()))
                }),
                "it is not a table of hooks by name",
            ),
        };
        installed.ok_or_else(|| HooksError::Unreadable {
            path: self.path.clone(),
            msg: shape.to_string(),
        })?;
        Ok(self.settings != before)
    }

    /// Take nit's hooks out, and nothing else. Whether anything changed.
    pub fn remove(&mut self) -> bool {
        let before = self.settings.clone();
        match self.provider {
            Provider::ClaudeCode => Self::remove_from(&mut self.settings),
            Provider::Antigravity => {
                if let Some(hooks) = self.settings.as_object_mut() {
                    hooks.shift_remove(ANTIGRAVITY_NAME);
                }
            }
        }
        self.settings != before
    }

    /// Replace the settings file in one step: a session reading it
    /// mid-write never sees half of it.
    pub fn save(&self) -> Result<(), HooksError> {
        let io = |error| HooksError::Io {
            path: self.path.clone(),
            error,
        };
        let mut text = serde_json::to_string_pretty(&self.settings).map_err(|e| io(e.into()))?;
        text.push('\n');
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        let partial = self.path.with_extension("json.nit-partial");
        fs::write(&partial, text).map_err(io)?;
        fs::rename(&partial, &self.path).map_err(io)
    }

    /// How nit's hooks are in `settings`.
    fn installed_in(settings: &Value) -> Installed {
        let mut ours = 0;
        let mut current = 0;
        for hook in HOOKS {
            let groups = settings["hooks"][hook.event].as_array();
            let groups = groups.map(Vec::as_slice).unwrap_or_default();
            ours += groups.iter().filter(|g| is_ours(g)).count();
            if groups.contains(&group(hook)) {
                current += 1;
            }
        }
        if current == HOOKS.len() && ours == HOOKS.len() {
            Installed::Current
        } else if ours == 0 {
            Installed::Missing
        } else {
            Installed::Outdated
        }
    }

    /// Put nit's hooks into `settings`, replacing any an older nit wrote.
    /// Everything else in the file is left as it was. `None` when the file's
    /// `hooks` is not something hooks can be added to.
    fn install_into(settings: &mut Value) -> Option<()> {
        Self::remove_from(settings);
        let root = settings.as_object_mut()?;
        let hooks = root
            .entry("hooks")
            .or_insert_with(|| json!({}))
            .as_object_mut()?;
        for hook in HOOKS {
            hooks
                .entry(hook.event)
                .or_insert_with(|| json!([]))
                .as_array_mut()?
                .push(group(hook));
        }
        Some(())
    }

    /// Take nit's hooks out of `settings`, and nothing else. An event left
    /// with no hooks, and a `hooks` left with no events, go too.
    fn remove_from(settings: &mut Value) {
        let Some(root) = settings.as_object_mut() else {
            return;
        };
        let Some(hooks) = root.get_mut("hooks").and_then(Value::as_object_mut) else {
            return;
        };
        let mut touched = false;
        for groups in hooks.values_mut().filter_map(Value::as_array_mut) {
            let before = groups.len();
            groups.retain(|g| !is_ours(g));
            touched |= groups.len() != before;
        }
        if !touched {
            return;
        }
        hooks.retain(|_, groups| groups.as_array().is_none_or(|g| !g.is_empty()));
        if hooks.is_empty() {
            root.remove("hooks");
        }
    }
}

/// Claude Code's own settings, when a harness names no config directory:
/// `$CLAUDE_CONFIG_DIR/settings.json`, else `~/.claude/settings.json`.
fn settings_path() -> Option<PathBuf> {
    let non_empty = |name: &str| env::var_os(name).filter(|v| !v.is_empty());
    let dir = match non_empty("CLAUDE_CONFIG_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => PathBuf::from(non_empty("HOME")?).join(".claude"),
    };
    Some(settings_in(&dir))
}

/// The settings file of one Claude Code config directory.
fn settings_in(dir: &Path) -> PathBuf {
    dir.join("settings.json")
}

/// The shell line for a hook. It cannot fail and cannot print: a hook
/// must never get in the agent's way.
fn command(reported: Reported) -> String {
    format!(
        "/bin/sh -c '[ -n \"${WORKER_ENV}\" ] && nit hook {} 2>/dev/null || true'",
        reported.word()
    )
}

/// nit's hooks as Antigravity's `hooks.json` has them, under nit's name.
/// Its hooks say which harness they are run by, since each harness is
/// answered in its own words; and they always answer, an empty answer
/// when there is nothing to say or nobody to ask.
fn antigravity_hooks() -> Value {
    let events = ANTIGRAVITY_HOOKS.iter().map(|(event, reported)| {
        let command = format!(
            "/bin/sh -c '[ -n \"${WORKER_ENV}\" ] && nit hook {} --provider {} 2>/dev/null \
             || echo {{}}'",
            reported.word(),
            Provider::Antigravity.name(),
        );
        let handler = json!({ "type": "command", "command": command, "timeout": TIMEOUT_SECS });
        (event.to_string(), json!([handler]))
    });
    Value::Object(events.collect())
}

/// The settings entry for a hook, as nit writes it.
fn group(hook: &Hook) -> Value {
    let mut group = Map::new();
    if let Some(matcher) = hook.matcher {
        group.insert("matcher".to_string(), json!(matcher));
    }
    group.insert(
        "hooks".to_string(),
        json!([{
            "type": "command",
            "command": command(hook.reported),
            "timeout": TIMEOUT_SECS,
        }]),
    );
    Value::Object(group)
}

/// Whether a settings entry is one nit wrote, in any version.
fn is_ours(group: &Value) -> bool {
    group["hooks"].as_array().is_some_and(|hooks| {
        hooks
            .iter()
            .any(|h| h["command"].as_str().is_some_and(|c| c.contains(MARKER)))
    })
}

impl Installed {
    /// `current`, `outdated` or `missing`.
    pub fn word(self) -> &'static str {
        match self {
            Installed::Current => "current",
            Installed::Outdated => "outdated",
            Installed::Missing => "missing",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A settings file with a person's own things in it.
    fn theirs() -> Value {
        json!({
            "model": "opus",
            "hooks": {
                "Stop": [{ "hooks": [{ "type": "command", "command": "say done" }] }],
                "SessionStart": [{ "hooks": [{ "type": "command", "command": "rex x" }] }],
            },
            "permissions": { "allow": ["Bash(ls:*)"] },
        })
    }

    #[test]
    fn setup_adds_the_hooks_and_leaves_the_rest_of_the_file_alone() {
        let mut settings = theirs();
        assert_eq!(Hooks::installed_in(&settings), Installed::Missing);
        Hooks::install_into(&mut settings).unwrap();
        assert_eq!(Hooks::installed_in(&settings), Installed::Current);

        assert_eq!(settings["model"], "opus");
        assert_eq!(settings["permissions"], theirs()["permissions"]);
        assert_eq!(
            settings["hooks"]["SessionStart"],
            theirs()["hooks"]["SessionStart"]
        );
        // Their Stop hook is still first; nit's is beside it.
        let stop = settings["hooks"]["Stop"].as_array().unwrap();
        assert_eq!(stop.len(), 2);
        assert_eq!(stop[0], theirs()["hooks"]["Stop"][0]);
        let ours = stop[1]["hooks"][0]["command"].as_str().unwrap();
        assert_eq!(
            ours,
            "/bin/sh -c '[ -n \"$NIT_WORKER\" ] && nit hook idle 2>/dev/null || true'"
        );
        // Order is kept: a person's file is not reshuffled.
        let keys: Vec<&String> = settings.as_object().unwrap().keys().collect();
        assert_eq!(keys, ["model", "hooks", "permissions"]);
    }

    #[test]
    fn setup_twice_is_the_same_as_once() {
        let mut once = theirs();
        Hooks::install_into(&mut once).unwrap();
        let mut twice = once.clone();
        Hooks::install_into(&mut twice).unwrap();
        assert_eq!(once, twice);
    }

    #[test]
    fn setup_into_an_empty_file_and_remove_leave_nothing_behind() {
        let mut settings = json!({});
        Hooks::install_into(&mut settings).unwrap();
        assert_eq!(Hooks::installed_in(&settings), Installed::Current);
        Hooks::remove_from(&mut settings);
        assert_eq!(settings, json!({}));
    }

    #[test]
    fn remove_takes_out_only_what_nit_put_in() {
        let mut settings = theirs();
        Hooks::install_into(&mut settings).unwrap();
        Hooks::remove_from(&mut settings);
        assert_eq!(settings, theirs());
        // And a file nit was never in is not touched at all.
        let mut untouched = json!({ "hooks": { "Stop": [] } });
        Hooks::remove_from(&mut untouched);
        assert_eq!(untouched, json!({ "hooks": { "Stop": [] } }));
    }

    #[test]
    fn hooks_from_another_nit_are_outdated_and_setup_replaces_them() {
        let mut settings = json!({
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "nit hook stop" }] }] }
        });
        assert_eq!(Hooks::installed_in(&settings), Installed::Outdated);
        Hooks::install_into(&mut settings).unwrap();
        assert_eq!(Hooks::installed_in(&settings), Installed::Current);
        assert_eq!(settings["hooks"]["Stop"].as_array().unwrap().len(), 1);
    }

    /// Antigravity's hooks file, read, with a person's own hook in it.
    fn antigravity(settings: Value) -> Hooks {
        Hooks {
            provider: Provider::Antigravity,
            path: PathBuf::from("/home/.gemini/config/hooks.json"),
            settings,
        }
    }

    #[test]
    fn antigravity_s_hooks_go_in_under_nit_s_name_beside_a_person_s_own() {
        let lint = json!({ "PostToolUse": [{ "matcher": "*", "hooks": [] }] });
        let mut hooks = antigravity(json!({ "lint": lint }));
        assert_eq!(hooks.installed(), Installed::Missing);
        assert!(hooks.install().unwrap());
        assert_eq!(hooks.installed(), Installed::Current);
        assert!(!hooks.install().unwrap());

        assert_eq!(hooks.settings["lint"], lint);
        assert_eq!(
            hooks.settings["nit"]["Stop"][0]["command"],
            "/bin/sh -c '[ -n \"$NIT_WORKER\" ] && nit hook idle --provider antigravity \
             2>/dev/null || echo {}'"
        );
        let events: Vec<&String> = hooks.settings["nit"].as_object().unwrap().keys().collect();
        assert_eq!(events, ["SessionStart", "PreInvocation", "Stop"]);

        assert!(hooks.remove());
        assert_eq!(hooks.settings, json!({ "lint": lint }));
    }

    #[test]
    fn antigravity_hooks_from_another_nit_are_outdated_and_setup_replaces_them() {
        let mut hooks = antigravity(json!({ "nit": { "Stop": [] } }));
        assert_eq!(hooks.installed(), Installed::Outdated);
        hooks.install().unwrap();
        assert_eq!(hooks.installed(), Installed::Current);
        assert!(antigravity(json!([])).install().is_err());
    }

    #[test]
    fn a_file_whose_hooks_are_not_a_table_is_refused() {
        assert!(Hooks::install_into(&mut json!({ "hooks": "none" })).is_none());
        assert!(Hooks::install_into(&mut json!([])).is_none());
    }
}
