//! What comes with a worktree given to nit: the agent's session in it,
//! found and brought to the config dir of the harness that resumes it;
//! and that nothing of that harness still runs there. And a session had
//! outside any worktree nit has, brought into a new one.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::SystemTime;

use chrono::{DateTime, Local};
use nit_core::config::{Config, FoundSession, Provider};

use super::AgentRun;

/// Which session a worker given to nit resumes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionChoice {
    /// The newest had in the worktree.
    Newest,
    /// This one, by its id.
    Id(String),
}

/// The session a worker given to nit resumes, ready in its harness's
/// config dir.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Handed {
    pub id: String,
    /// It was not named: it is the newest had there.
    pub newest: bool,
    /// Its transcript, in the harness's config dir; `None` where nit does
    /// not know where the harness keeps sessions.
    pub file: Option<PathBuf>,
    pub written: Option<SystemTime>,
    pub first_prompt: Option<String>,
    /// The transcript it was copied from, under another config dir, or
    /// another directory's name.
    pub copied_from: Option<PathBuf>,
    /// The directory it was had in, when that is not where it resumes.
    pub moved_from: Option<PathBuf>,
}

/// The session `choice` names, of `run`'s harness, had in `cwd`. Looked
/// for in the harness's config dir, else in the user's own; one found
/// in the user's own is copied (its transcript, and the directory of
/// the same name beside it) into the harness's, never moved.
pub fn session_for(
    run: &AgentRun,
    config: &Config,
    cwd: &Path,
    choice: &SessionChoice,
) -> Result<Handed, String> {
    let provider = run.provider;
    let harness = run.config_dir.as_deref();
    let Some(home) = provider.sessions_dir(harness, cwd) else {
        return match choice {
            SessionChoice::Id(id) => {
                not_another_harness(run, config, cwd, id)?;
                Ok(Handed {
                    id: id.clone(),
                    newest: false,
                    file: None,
                    written: None,
                    first_prompt: None,
                    copied_from: None,
                    moved_from: None,
                })
            }
            SessionChoice::Newest => Err(format!(
                "nit does not know where {} keeps its sessions: give the `session` to \
                 resume, or `new` for a new one",
                provider.title()
            )),
        };
    };
    let places = places(run, cwd);

    let found = places.iter().find_map(|(config_dir, dir)| {
        let found = match choice {
            SessionChoice::Newest => provider.sessions_in(*config_dir, cwd)?.into_iter().next(),
            SessionChoice::Id(id) => provider
                .sessions_in(*config_dir, cwd)?
                .into_iter()
                .find(|session| &session.id == id),
        };
        found.map(|session| (dir, session))
    });
    let Some((dir, session)) = found else {
        let looked: Vec<String> = places
            .iter()
            .map(|(_, dir)| dir.display().to_string())
            .collect();
        let looked = looked.join(" and ");
        return Err(match choice {
            SessionChoice::Id(id) => {
                not_another_harness(run, config, cwd, id)?;
                format!(
                    "agent `{}` runs in {}, which has no session `{id}` for {}: looked in {looked}",
                    run.agent,
                    provider.title(),
                    cwd.display()
                )
            }
            SessionChoice::Newest => format!(
                "no {} session was had in {}: looked in {looked}. Give the `session` to \
                 resume, or `new` for a new one",
                provider.title(),
                cwd.display()
            ),
        });
    };

    let FoundSession {
        id,
        file,
        written,
        first_prompt,
        ..
    } = session;
    let newest = *choice == SessionChoice::Newest;
    if same_path(dir, &home) {
        return Ok(Handed {
            id,
            newest,
            file: Some(file),
            written: Some(written),
            first_prompt,
            copied_from: None,
            moved_from: None,
        });
    }
    let copy = home.join(format!("{id}.jsonl"));
    copy_session(&file, &copy).map_err(|e| {
        format!(
            "could not copy session `{id}` from {} to {}: {e}",
            file.display(),
            copy.display()
        )
    })?;
    Ok(Handed {
        id,
        newest,
        file: Some(copy),
        written: Some(written),
        first_prompt,
        copied_from: Some(file),
        moved_from: None,
    })
}

/// The sessions of `run`'s harness had in `cwd`, newest first: in its
/// config dir, then in the user's own, one in both listed once (the
/// harness's). Each with whether it is the user's own, which resuming it
/// copies. Empty where nit does not know where the harness keeps them.
pub fn sessions_had(run: &AgentRun, cwd: &Path) -> Vec<(FoundSession, bool)> {
    let mut had: Vec<(FoundSession, bool)> = Vec::new();
    for (config_dir, _) in places(run, cwd) {
        let own = config_dir.is_none() && run.config_dir.is_some();
        for session in run
            .provider
            .sessions_in(config_dir, cwd)
            .unwrap_or_default()
        {
            if !had.iter().any(|(seen, _)| seen.id == session.id) {
                had.push((session, own));
            }
        }
    }
    had.sort_by(|(a, _), (b, _)| b.written.cmp(&a.written).then_with(|| a.id.cmp(&b.id)));
    had
}

/// Where `run`'s harness keeps the sessions had in `cwd`, each with the
/// config dir it is under: the harness's, then the user's own if that is
/// another. Empty where nit does not know.
fn places<'a>(run: &'a AgentRun, cwd: &Path) -> Vec<(Option<&'a Path>, PathBuf)> {
    let harness = run.config_dir.as_deref();
    let Some(home) = run.provider.sessions_dir(harness, cwd) else {
        return Vec::new();
    };
    let mut places = vec![(harness, home.clone())];
    if let Some(own) = run.provider.sessions_dir(None, cwd) {
        if !same_path(&own, &home) {
            places.push((None, own));
        }
    }
    places
}

/// Session `id` of `run`'s harness, had in `main` (the repo's main
/// checkout) or anywhere else, brought to `to`, a worktree nit is making
/// for it: its transcript (and the directory beside it) copied, never
/// moved, into `to`'s directory in the harness's config dir. Looked for
/// in the harness's config dir, else the user's own; in `main`'s
/// directory first. Refused while a process of the harness runs where
/// it was had. With no `id`, refused, listing the sessions had in
/// `main`, newest first, to pick from.
pub fn session_moved(
    run: &AgentRun,
    main: &Path,
    id: Option<&str>,
    to: &Path,
) -> Result<Handed, String> {
    let provider = run.provider;
    let harness = run.config_dir.as_deref();
    let Some(home) = provider.sessions_dir(harness, to) else {
        return Err(format!(
            "agent `{}` runs in {}, whose sessions nit does not know where to find: only a \
             Claude Code session can be moved into a new worktree. Name an agent of Claude \
             Code (`agent`)",
            run.agent,
            provider.title()
        ));
    };
    // The harness's config dir first, then the user's own if that is
    // another.
    let places: Vec<Option<&Path>> = places(run, main)
        .into_iter()
        .map(|(config_dir, _)| config_dir)
        .collect();
    let looked = || {
        let dirs: Vec<String> = places
            .iter()
            .filter_map(|place| provider.config_home(*place))
            .map(|home| home.join("projects").display().to_string())
            .collect();
        dirs.join(" and ")
    };

    let Some(id) = id else {
        let had = sessions_had(run, main);
        if had.is_empty() {
            return Err(format!(
                "no session was given, and none was had in {}: looked in {}. Give the \
                 `session` to move",
                main.display(),
                looked()
            ));
        }
        let listed: Vec<String> = had.iter().map(|(session, _)| listed(session)).collect();
        return Err(format!(
            "give the `session` to move: those had in {}, newest first:\n{}",
            main.display(),
            listed.join("\n")
        ));
    };

    let found = places.iter().find_map(|place| {
        provider
            .sessions_in(*place, main)?
            .into_iter()
            .find(|session| session.id == id)
            .map(|session| FoundSession {
                cwd: session.cwd.clone().or_else(|| Some(main.to_path_buf())),
                ..session
            })
            .or_else(|| provider.find_session(*place, id))
    });
    let Some(session) = found else {
        return Err(format!(
            "there is no {} session `{id}`: looked in {}",
            provider.title(),
            looked()
        ));
    };
    if let Some(cwd) = &session.cwd {
        if let Some((pid, program)) = running_at(run, cwd) {
            return Err(format!(
                "{program} (pid {pid}) is running in {}, where session `{id}` was had: stop \
                 it first, so the conversation is not carried on by two at once",
                cwd.display()
            ));
        }
    }

    let copy = home.join(format!("{id}.jsonl"));
    let copied_from = if same_path(&session.file, &copy) {
        None
    } else {
        copy_session(&session.file, &copy).map_err(|e| {
            format!(
                "could not copy session `{id}` from {} to {}: {e}",
                session.file.display(),
                copy.display()
            )
        })?;
        Some(session.file)
    };
    Ok(Handed {
        id: session.id,
        newest: false,
        file: Some(copy),
        written: Some(session.written),
        first_prompt: session.first_prompt,
        copied_from,
        moved_from: session.cwd,
    })
}

/// A session, on a line of a list to pick from: its id, when it was last
/// written, and what was first said in it.
fn listed(session: &FoundSession) -> String {
    let at = DateTime::<Local>::from(session.written).format("%b %d %H:%M");
    let said = session.first_prompt.as_deref().unwrap_or("");
    let said: String = match said.char_indices().nth(80) {
        Some((cut, _)) => format!("{}…", &said[..cut]),
        None => said.to_string(),
    };
    format!("  {}  {at}  {said}", session.id)
}

/// That session `id` is not another harness's, which `run`'s could not
/// resume.
fn not_another_harness(
    run: &AgentRun,
    config: &Config,
    cwd: &Path,
    id: &str,
) -> Result<(), String> {
    for (_, harness) in config.harnesses() {
        let other = harness.provider();
        if other == run.provider {
            continue;
        }
        let file = other.session_file(harness.config_dir(), cwd, id);
        if file.is_some_and(|file| file.exists()) {
            return Err(format!(
                "`{id}` is a {} session, and agent `{}` runs in {}: name an agent of {} \
                 (`agent`)",
                other.title(),
                run.agent,
                run.provider.title(),
                other.title()
            ));
        }
    }
    Ok(())
}

fn same_path(a: &Path, b: &Path) -> bool {
    a == b || matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// Copy a session's transcript `from` to `to`, and the directory beside
/// it of the same name (its subagents' transcripts, its tool results),
/// if it has one.
fn copy_session(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::copy(from, to)?;
    let beside = from.with_extension("");
    if beside.is_dir() {
        copy_dir(&beside, &to.with_extension(""))?;
    }
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_dir(&entry.path(), &target)?;
        } else {
            fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// A process of the harness `run` runs, whose working directory is in
/// `path`: an agent still at work there, which a worker resuming its
/// session would write the same conversation as. Best effort: a
/// process of another account, or in a container, is not seen.
pub fn running_in(run: &AgentRun, path: &Path) -> Option<(u32, String)> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    running_where(run, |cwd| cwd.starts_with(&path))
}

/// A process of the harness `run` runs, whose working directory is
/// `path` itself (not one below it, as a worktree in `.nit/` is below
/// the main checkout): an agent still at work in a session had there.
/// Best effort, as [`running_in`].
pub fn running_at(run: &AgentRun, path: &Path) -> Option<(u32, String)> {
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    running_where(run, |cwd| cwd == path)
}

fn running_where(run: &AgentRun, at: impl Fn(&Path) -> bool) -> Option<(u32, String)> {
    let programs = programs_of(run.provider, &run.bin);
    let me = process::id();
    processes().into_iter().find_map(|p| {
        if p.pid == me || !at(&p.cwd) {
            return None;
        }
        let name = p.names.into_iter().find(|name| programs.contains(name))?;
        Some((p.pid, name))
    })
}

/// The names a harness's program runs under: its provider's, and the
/// file name of the harness's own.
fn programs_of(provider: Provider, bin: &str) -> Vec<String> {
    let mut names = vec![provider.bin().to_string()];
    if let Some(name) = Path::new(bin).file_name() {
        names.push(name.to_string_lossy().to_string());
    }
    names
}

/// A process, with its working directory and the name it runs under.
struct Process {
    pid: u32,
    /// The names it runs under: the one its program was run by, and the
    /// kernel's (a script's own name, where the first is its
    /// interpreter's).
    names: Vec<String>,
    cwd: PathBuf,
}

/// The processes this account can see, from `/proc`.
#[cfg(target_os = "linux")]
fn processes() -> Vec<Process> {
    let Ok(entries) = fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let pid: u32 = entry.file_name().to_str()?.parse().ok()?;
            let dir = entry.path();
            let cwd = fs::read_link(dir.join("cwd")).ok()?;
            let run_by = fs::read(dir.join("cmdline")).ok().and_then(|line| {
                let first = line.split(|b| *b == 0).next()?;
                let first = String::from_utf8_lossy(first).to_string();
                Some(Path::new(&first).file_name()?.to_string_lossy().to_string())
            });
            let comm = fs::read_to_string(dir.join("comm"))
                .ok()
                .map(|comm| comm.trim().to_string());
            let names = run_by
                .into_iter()
                .chain(comm)
                .filter(|n| !n.is_empty())
                .collect();
            Some(Process { pid, names, cwd })
        })
        .collect()
}

/// The processes this account can see, from `lsof`.
#[cfg(not(target_os = "linux"))]
fn processes() -> Vec<Process> {
    let Ok(out) = process::Command::new("lsof")
        .args(["-w", "+c", "0", "-d", "cwd", "-F", "pcn"])
        .output()
    else {
        return Vec::new();
    };
    let mut found = Vec::new();
    let (mut pid, mut name) = (None, String::new());
    for line in String::from_utf8_lossy(&out.stdout).lines() {
        let (tag, value) = line.split_at(line.len().min(1));
        match tag {
            "p" => pid = value.parse().ok(),
            "c" => name = value.to_string(),
            "n" => {
                if let Some(pid) = pid {
                    found.push(Process {
                        pid,
                        names: vec![name.clone()],
                        cwd: PathBuf::from(value),
                    });
                }
            }
            _ => {}
        }
    }
    found
}
