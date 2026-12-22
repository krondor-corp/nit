//! The terminal UI: `nit` with no command.
//!
//! On one repo, its workers as tabs; for the worker you are on, its
//! threads, then one thread as a conversation (each message with what
//! changed by then), then one message's changes, or the worker's whole
//! diff. `c` writes what fits where you are: a new thread, or the next
//! message in one, quoting the lines selected. It is a client like the
//! CLI: everything it shows and does is a procedure call to this user's
//! daemon.
//!
//! - [`feed`]: what it reads, on a thread of its own, as the daemon
//!   says it changed.
//! - [`app`]: its state, and what each key does ([`keys`]).
//! - [`render`]: drawing it. [`diff`] and [`highlight`] read and colour
//!   a snapshot's diff.
//! - [`screen`]: the terminal, taken and given back.

pub mod app;
pub mod diff;
pub mod feed;
pub mod highlight;
pub mod keys;
pub mod memory;
pub mod render;
pub mod screen;

use std::env;
use std::io;
use std::process::{Command, Stdio};
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyEventKind};

use crate::browser::Browser;
use crate::cli::client::{Client, ClientError};
use crate::cli::editor::Draft;
use crate::context::Ctx;
use app::{App, Outside};
use feed::Feed;
use memory::Memory;
use screen::Screen;

/// How long a wait for a key lasts before the feed is looked at again.
const TICK: Duration = Duration::from_millis(100);

#[derive(Debug, thiserror::Error)]
pub enum TuiError {
    #[error("the terminal: {0}")]
    Terminal(#[from] io::Error),
    #[error(transparent)]
    Client(#[from] ClientError),
}

/// Run the TUI until it is quit.
pub fn run(ctx: &Ctx) -> Result<(), TuiError> {
    // Read once before taking the screen, so a daemon that won't answer
    // is said plainly, on a terminal left as it was.
    let feed = Feed::read(&ctx.client, None)?;
    let socket = ctx.paths.socket();
    let mut app = App::new(Client::new(socket), feed);
    let here = env::current_dir().unwrap_or_default();
    let data = ctx.paths.data_dir().to_path_buf();
    app.memory = Memory::load(&data);
    app.go_to(app.memory.open_on(&app.feed.repos, &here));
    let updates = Feed::follow(socket, app.watching.clone());
    let browser = Browser::here();
    let mut screen = Screen::enter()?;
    while !app.quit {
        screen
            .terminal
            .draw(|frame| render::draw(frame, &mut app))?;
        if event::poll(TICK)? {
            if let Event::Key(key) = event::read()? {
                if key.kind == KeyEventKind::Press {
                    let outside = match (app.typing(), app.leader) {
                        (true, _) => app.type_key(key),
                        (false, true) => {
                            app.leader_key(key);
                            None
                        }
                        (false, false) => keys::action(key).and_then(|action| app.handle(action)),
                    };
                    if let Some(outside) = outside {
                        go_outside(outside, browser.as_ref(), &mut screen, &mut app)?;
                    }
                }
            }
        }
        while let Ok(read) = updates.try_recv() {
            app.feed_in(read);
        }
    }
    Ok(())
}

/// Do what the app can't on its own screen.
fn go_outside(
    outside: Outside,
    browser: Option<&Browser>,
    screen: &mut Screen,
    app: &mut App,
) -> io::Result<()> {
    match outside {
        Outside::Write { compose, template } => {
            let draft = screen.lend(|| Draft::edit(compose.file(), &template))?;
            match draft {
                Ok(draft) => match app.written(compose, draft.text()) {
                    Ok(()) => draft.discard(),
                    Err(error) => app.fail(format!(
                        "{error}: what you wrote is in {}",
                        draft.path().display()
                    )),
                },
                Err(error) => app.fail(error.to_string()),
            }
        }
        Outside::Run {
            command,
            takes_terminal,
        } => {
            let Some((program, args)) = command.split_first() else {
                return Ok(());
            };
            let mut run = Command::new(program);
            run.args(args);
            let status = if takes_terminal {
                // A session that holds the terminal is a tmux in this
                // one: tmux won't start inside itself while it sees it.
                run.env_remove("TMUX");
                screen.lend(|| run.status())?
            } else {
                run.output().map(|out| out.status)
            };
            match status {
                Ok(status) if status.success() => app.say(format!("opened: {}", command.join(" "))),
                Ok(status) => app.fail(format!("{} exited with {status}", command.join(" "))),
                Err(error) => app.fail(format!("could not run {program}: {error}")),
            }
        }
        Outside::Browse { what, url } => {
            // Opened where you are if this process can reach a browser
            // there; on your clipboard, through the terminal, if not.
            let not_opened = match browser {
                Some(browser) => match open(&browser.command(&url)) {
                    Ok(()) => {
                        app.say(format!("opened {what}: {url}"));
                        return Ok(());
                    }
                    Err(why) => format!("could not open it ({why}); "),
                },
                None => String::new(),
            };
            match screen.copy(&url) {
                Ok(()) => app.say(format!("{not_opened}copied {what}: {url}")),
                Err(error) => app.fail(format!(
                    "{not_opened}could not copy {what} ({url}): {error}"
                )),
            }
        }
    }
    Ok(())
}

/// Run a browser's `command`, which opens a link and exits; what went
/// wrong, if it did.
fn open(command: &[String]) -> Result<(), String> {
    let Some((program, args)) = command.split_first() else {
        return Err("no command".to_string());
    };
    let out = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .output()
        .map_err(|error| format!("{program}: {error}"))?;
    if out.status.success() {
        return Ok(());
    }
    let said = String::from_utf8_lossy(&out.stderr).trim().to_string();
    Err(match said.lines().last() {
        Some(last) => format!("{program}: {last}"),
        None => format!("{program} exited with {}", out.status),
    })
}
