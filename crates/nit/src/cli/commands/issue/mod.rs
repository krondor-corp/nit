//! `nit issue …` — Linear issues, and the documents they link to. Also
//! what an agent in a worker's session runs to read its issue again.

pub mod ls;
pub mod pickup;
pub mod show;

use crate::cli::op::command_enum;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum IssueCommand {
        /// List a Linear team's issues
        #[command(visible_alias = "list")]
        Ls(ls::Ls),
        /// Print an issue and the documents it links to
        Show(show::Show),
        /// Show what the pickup rules would do with each unstarted issue
        Pickup(pickup::Pickup),
    }
}
