//! `nit config linear …` — the Linear API keys nit reads issues through.

pub mod connect;
pub mod disconnect;
pub mod ls;

use crate::cli::op::command_enum;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum LinearCommand {
        /// Give nit a Linear API key, under a name
        Connect(connect::Connect),
        /// List the Linear connections
        #[command(visible_alias = "list")]
        Ls(ls::Ls),
        /// Forget a Linear connection and its key
        Disconnect(disconnect::Disconnect),
    }
}
