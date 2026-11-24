//! The `nit` command line.
//!
//! Every command is a call to this account's daemon through a typed
//! client ([`client`]), except `nit serve`, which is the daemon.
//!
//! Every subcommand is a struct implementing [`op::Op`]. Results go to
//! stdout (as JSON under `--json`); progress and errors go to stderr.

pub mod client;
pub mod commands;
pub mod ctx;
pub mod daemon;
pub mod editor;
pub mod op;
pub mod ui;

use clap::Parser;

use commands::{
    config as config_cmd, daemon as daemon_cmd, hook, info, issue, mcp, repo, serve, spawn,
    version, whoami, worker, worktree,
};
use op::command_enum;

#[derive(Parser)]
#[command(
    name = "nit",
    about = "Local worktrees, and a client for a nit server",
    disable_help_subcommand = true
)]
pub struct Cli {
    /// Print results as JSON
    #[arg(long, global = true)]
    pub json: bool,

    /// Plain output: no color or symbols (for scripts)
    #[arg(long, global = true)]
    pub plain: bool,

    #[command(subcommand)]
    pub command: Command,
}

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum Command {
        /// The worktrees nit tracks: make, list, remove
        #[command(subcommand, visible_alias = "wt")]
        Worktree(worktree::WorktreeCommand),
        /// Run this account's daemon in the foreground
        Serve(serve::Serve),
        /// This account's daemon: status, start, stop, restart
        #[command(subcommand)]
        Daemon(daemon_cmd::DaemonCommand),
        /// Who the server takes this machine to be
        Whoami(whoami::Whoami),
        /// What the server is and what it can be asked
        Info(info::Info),
        /// The repos on the server that work is spawned in
        #[command(subcommand)]
        Repo(repo::RepoCommand),
        /// Everything you set: harnesses, agents, pickup rules, the system prompt, Linear
        #[command(subcommand)]
        Config(config_cmd::ConfigCommand),
        /// Linear issues, and the documents they link to
        #[command(subcommand)]
        Issue(issue::IssueCommand),
        /// Start a worker on the server: a worktree and an agent in it
        Spawn(spawn::Spawn),
        /// The workers running on the server
        #[command(subcommand, visible_alias = "workers")]
        Worker(worker::WorkerCommand),
        /// Report what an agent is doing (run by its hooks, not by hand)
        #[command(hide = true)]
        Hook(hook::Hook),
        /// What an agent connected to the daemon over MCP is offered
        #[command(subcommand)]
        Mcp(mcp::McpCommand),
        /// Print the version
        Version(version::Version),
    }
}
