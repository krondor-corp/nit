//! `nit repo …` — the checkouts on the server's machine that work is
//! spawned in. Server commands: each is one procedure.

pub mod add;
pub mod ls;
pub mod rm;

use crate::cli::op::command_enum;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum RepoCommand {
        /// Register a checkout on the server's machine, by name
        Add(add::Add),
        /// List the registered repos
        #[command(visible_alias = "list")]
        Ls(ls::Ls),
        /// Forget a repo (nothing on disk is touched)
        Rm(rm::Rm),
    }
}
