//! The `nit` command line.
//!
//! Two kinds of command:
//!
//! * **Local** (`nit worktree …`, `nit agent …`): this machine only. No server, no login,
//!   no network.
//! * **Server** (`nit login`, `whoami`, `info`, `repo`, `spawn`, `worker`,
//!   `docs`, `mcp`): a typed client
//!   ([`client`]) over the server's procedures.
//!
//! Every subcommand is a struct implementing [`op::Op`]. Results go to
//! stdout (as JSON under `--json`); progress and errors go to stderr.

pub mod client;
pub mod commands;
pub mod config;
pub mod ctx;
pub mod daemon;
pub mod editor;
pub mod op;
pub mod ui;

use clap::Parser;

use commands::{
    agent, briefing, config as config_cmd, daemon as daemon_cmd, hook, info, issue, key, linear,
    login, logout, mcp, pickup, repo, serve, spawn, version, whoami, worker, worktree,
};
use op::command_enum;

#[derive(Parser)]
#[command(
    name = "nit",
    about = "Local worktrees, and a client for a nit server",
    disable_help_subcommand = true
)]
pub struct Cli {
    /// Another nit daemon's address, to talk to it and not this account's
    #[arg(long, global = true, env = "NIT_SERVER")]
    pub server: Option<String>,

    /// API key for it (over NIT_API_KEY and the saved login)
    #[arg(long, global = true, env = "NIT_API_KEY", hide_env_values = true)]
    pub api_key: Option<String>,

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
        /// The API keys other callers use to reach this daemon
        #[command(subcommand)]
        Key(key::KeyCommand),
        /// Save another daemon's address and an API key for it
        Login(login::Login),
        /// Forget the saved login
        Logout(logout::Logout),
        /// Who the server takes this machine to be
        Whoami(whoami::Whoami),
        /// What the server is and what it can be asked
        Info(info::Info),
        /// The repos on the server that work is spawned in
        #[command(subcommand)]
        Repo(repo::RepoCommand),
        /// nit's config: harnesses, agents, and each repo's pickup rules
        #[command(subcommand)]
        Config(config_cmd::ConfigCommand),
        /// What nit tells every worker's agent first: show, edit, reset
        #[command(subcommand)]
        Briefing(briefing::BriefingCommand),
        /// The Linear API keys nit reads issues through
        #[command(subcommand)]
        Linear(linear::LinearCommand),
        /// Linear issues, and the documents they link to
        #[command(subcommand)]
        Issue(issue::IssueCommand),
        /// What the pickup rules would do, and picking up now
        #[command(subcommand)]
        Pickup(pickup::PickupCommand),
        /// Start a worker on the server: a worktree and an agent in it
        Spawn(spawn::Spawn),
        /// The workers running on the server
        #[command(subcommand, visible_alias = "workers")]
        Worker(worker::WorkerCommand),
        /// Set agents on this machine up to report to nit
        #[command(subcommand)]
        Agent(agent::AgentCommand),
        /// Report what an agent is doing (run by its hooks, not by hand)
        #[command(hide = true)]
        Hook(hook::Hook),
        /// Connect an agent to the server over MCP
        #[command(subcommand)]
        Mcp(mcp::McpCommand),
        /// Print the version
        Version(version::Version),
    }
}
