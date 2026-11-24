//! `nit config …` — everything the account sets, in one place: the
//! config file (harnesses, agents, each repo's pickup rules), the system
//! prompt workers are given, the Linear connections, and nit's hooks in
//! each harness. All of it is the daemon's to read and write; these
//! commands ask it to.

pub mod agent;
pub mod edit;
pub mod linear;
pub mod prompt;
pub mod show;

use crate::cli::op::command_enum;

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum ConfigCommand {
        /// Print the config file: harnesses, agents, repos' pickup rules
        Show(show::Show),
        /// Edit it in $EDITOR; a mistake is refused, not saved
        Edit(edit::Edit),
        /// The harnesses and agents as the daemon finds them, and nit's hooks in each harness
        #[command(subcommand)]
        Agent(agent::AgentCommand),
        /// What every worker's agent is told first: show, edit, reset
        #[command(subcommand)]
        Prompt(prompt::PromptCommand),
        /// The Linear API keys nit reads issues through
        #[command(subcommand)]
        Linear(linear::LinearCommand),
    }
}
