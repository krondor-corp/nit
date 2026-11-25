//! The `nit` binary: argument parsing, logging setup, and dispatch. The
//! work is in the `nit_cli` library beside it.

use std::env;
use std::error::Error;
use std::io::{self, IsTerminal};
use std::process::ExitCode;

use clap::{CommandFactory, Parser};
use nit_core::paths::AppPaths;
use tracing_subscriber::EnvFilter;

use nit_cli::cli::commands::Tui;
use nit_cli::cli::op::{LogSink, Op};
use nit_cli::cli::ui;
use nit_cli::cli::{Cli, Command};
use nit_cli::context::daemon::NO_AUTOSTART_ENV;
use nit_cli::context::{AppCtx, Flags};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            ui::print_error(e.as_ref());
            ExitCode::FAILURE
        }
    }
}

/// Route tracing per the command's [`LogSink`]. `RUST_LOG` overrides the
/// level either way.
fn init_tracing(sink: LogSink) {
    let level = match sink {
        LogSink::Stderr => "warn",
        LogSink::Daemon => "info",
    };
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new(level));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_writer(io::stderr)
        // A daemon started in the background has a file for its stderr.
        .with_ansi(io::stderr().is_terminal())
        .init();
}

fn run() -> Result<(), Box<dyn Error>> {
    let cli = Cli::parse();

    // The one place nit reads where its files are; everything below is
    // handed `paths`.
    let paths = AppPaths::from_env()?;

    // Best effort: a command that needs a directory says so itself.
    let _ = paths.ensure();

    let sink = cli
        .command
        .as_ref()
        .map_or(LogSink::Stderr, |command| command.log_sink());
    init_tracing(sink);

    // Everything resolvable before we know which command this is.
    let app = AppCtx::load(
        paths,
        Flags {
            json: cli.json,
            plain: cli.plain,
            autostart: env::var_os(NO_AUTOSTART_ENV).is_none_or(|v| v.is_empty()),
        },
    );

    // Process-wide state, in one place, before any thread exists.
    app.set_globals();

    // `nit` alone is the terminal UI, where there is a terminal for it.
    let command = match cli.command {
        Some(command) => Some(command),
        None if io::stdin().is_terminal() && io::stdout().is_terminal() => {
            Some(Command::Tui(Tui {}))
        }
        None => None,
    };
    match command {
        None => {
            Cli::command().print_help()?;
            println!();
            Ok(())
        }
        Some(ref command) => {
            let app = command.build_context(app)?;
            let output = command.run(app)?.to_string();
            if !output.is_empty() {
                println!("{output}");
            }
            Ok(())
        }
    }
}
