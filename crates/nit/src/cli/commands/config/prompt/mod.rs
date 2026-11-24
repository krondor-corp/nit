//! `nit config prompt …` — what nit adds to the system prompt of every
//! worker's agent: where it is working, what it can call, how to
//! proceed. Yours to read and change.

pub mod edit;
pub mod reset;
pub mod show;

use std::fmt;

use nit_api::prompt::PromptInfo;

use crate::cli::op::{command_enum, Render};

command_enum! {
    #[derive(clap::Subcommand)]
    pub enum PromptCommand {
        /// Print the system prompt every worker's agent is given
        Show(show::Show),
        /// Edit it in $EDITOR
        Edit(edit::Edit),
        /// Go back to the one nit ships
        Reset(reset::Reset),
    }
}

impl Render for PromptInfo {
    /// The text alone, so it can be piped or compared.
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text.trim_end())
    }
}
