//! The `nit` command line.
//!
//! Every subcommand is a struct implementing [`op::Op`]; what each runs
//! against is in [`crate::context`]. Results go to stdout (as JSON under
//! `--json`); progress and errors go to stderr.

#[macro_use]
pub mod op;

pub mod client;
pub mod commands;
pub mod editor;
pub mod ui;

use clap::Parser;
use nit_core::VERSION;

#[derive(Parser, Debug)]
#[command(
    name = "nit",
    version = VERSION,
    about = "Worktrees and the agents working in them",
    disable_help_subcommand = true,
    after_help = "With no command, in a terminal, nit opens its terminal UI.\nUse `nit <command> --help` for more about a command."
)]
pub struct Cli {
    /// Print results as JSON
    #[arg(long, global = true)]
    pub json: bool,

    /// Plain output: no color or symbols (for scripts)
    #[arg(long, global = true)]
    pub plain: bool,

    #[command(subcommand)]
    pub command: Option<Command>,
}

// What each command is for is the doc comment on its own struct.
crate::command_enum! {
    (Tui, commands::Tui),
    (Web, commands::Web),
    #[command(visible_alias = "wt")]
    (Worktree, commands::Worktree),
    (Spawn, commands::Spawn),
    #[command(visible_alias = "workers")]
    (Worker, commands::Worker),
    (Issue, commands::Issue),
    (Repo, commands::Repo),
    (Config, commands::Config),
    (Daemon, commands::Daemon),
    (Serve, commands::Serve),
    (Info, commands::Info),
    (Mcp, commands::Mcp),
    #[command(hide = true)]
    (Hook, commands::Hook),
    (Version, commands::Version),
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::op::{LogSink, Op};

    fn sink(args: &[&str]) -> LogSink {
        Cli::parse_from(args)
            .command
            .expect("a subcommand")
            .log_sink()
    }

    #[test]
    fn only_the_daemon_itself_logs_as_one() {
        assert_eq!(sink(&["nit", "serve"]), LogSink::Daemon);
        assert_eq!(sink(&["nit", "serve", "--detached"]), LogSink::Daemon);
    }

    #[test]
    fn everything_else_logs_to_stderr() {
        for args in [
            &["nit", "daemon", "status"][..],
            &["nit", "daemon", "start"],
            &["nit", "wt", "ls"],
            &["nit", "config", "prompt", "show"],
            &["nit", "hook", "idle"],
            &["nit", "version"],
        ] {
            assert_eq!(sink(args), LogSink::Stderr, "{args:?}");
        }
    }
}
