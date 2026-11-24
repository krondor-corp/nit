//! `nit key …` — the API keys callers other than this account use: a
//! daemon reached over TCP from somewhere else. Server commands, and
//! only the account itself may run them.

pub mod create;
pub mod ls;
pub mod revoke;

use crate::cli::op::command_enum;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum KeyCommand {
        /// Mint a key. The token is printed once and can't be read back
        Create(create::Create),
        /// List keys, revoked ones included
        #[command(visible_alias = "list")]
        Ls(ls::Ls),
        /// Stop a key working
        Revoke(revoke::Revoke),
    }
}
