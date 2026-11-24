//! `nit worker …` — the worktrees that have an agent in them. Starting
//! one is `nit spawn`.

pub mod ls;
pub mod rm;
pub mod send;

use crate::cli::op::command_enum;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum WorkerCommand {
        /// List workers and how each is doing
        #[command(visible_alias = "list")]
        Ls(ls::Ls),
        /// Type a message into a worker's session
        Send(send::Send),
        /// End a worker's session and remove its worktree (the branch is kept)
        Rm(rm::Rm),
    }
}
