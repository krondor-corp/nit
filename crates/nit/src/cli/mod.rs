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
pub mod editor;
pub mod op;
pub mod ui;

use clap::Parser;

use commands::{
    agent, docs, hook, info, login, logout, mcp, repo, spawn, version, whoami, worker, worktree,
};
use op::command_enum;

#[derive(Parser)]
#[command(
    name = "nit",
    about = "Local worktrees, and a client for a nit server",
    disable_help_subcommand = true
)]
pub struct Cli {
    /// The nit server's URL (over NIT_SERVER and the saved login)
    #[arg(long, global = true, env = "NIT_SERVER")]
    pub server: Option<String>,

    /// API key (over NIT_API_KEY and the saved login)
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
        /// Worktrees in this repository, under .nit/ (no server needed)
        #[command(subcommand, visible_alias = "wt")]
        Worktree(worktree::WorktreeCommand),
        /// Save a server and an API key for it (keys are made on the server)
        Login(login::Login),
        /// Forget the saved login
        Logout(logout::Logout),
        /// Which key this machine uses, and the workspace it acts in
        Whoami(whoami::Whoami),
        /// What the server is and what it can be asked
        Info(info::Info),
        /// The repos on the server that work is spawned in
        #[command(subcommand)]
        Repo(repo::RepoCommand),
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
        /// The workspace's shared context: skills, docs, roadmaps
        #[command(subcommand, visible_alias = "doc")]
        Docs(docs::DocsCommand),
        /// Connect an agent to the server over MCP
        #[command(subcommand)]
        Mcp(mcp::McpCommand),
        /// Print the version
        Version(version::Version),
    }
}
