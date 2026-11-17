//! The `nit` binary. See [`cli`].

mod cli;

use std::process::ExitCode;

use clap::Parser;

use cli::ctx::Ctx;
use cli::op::Op;
use cli::ui;
use cli::Cli;

fn main() -> ExitCode {
    let cli = Cli::parse();
    ui::set_plain(cli.plain);
    ui::set_json(cli.json);

    let ctx = match Ctx::load(&cli) {
        Ok(ctx) => ctx,
        Err(e) => {
            ui::print_error(&e);
            return ExitCode::FAILURE;
        }
    };
    match cli.command.run(&ctx) {
        Ok(output) => {
            let text = output.to_string();
            if !text.is_empty() {
                println!("{text}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            ui::print_error(&e);
            ExitCode::FAILURE
        }
    }
}
