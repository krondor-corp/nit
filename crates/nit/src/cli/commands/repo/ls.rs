//! `nit repo ls`.

use std::fmt;

use clap::Args;
use nit_api::repos::{RepoLs, RepoLsOutput, Standing};

use crate::cli::commands::ServerError;
use crate::cli::op::{Op, Output, Render};
use crate::context::{AppCtx, Ctx};

#[derive(Args, Debug, Clone)]
pub struct Ls {}

impl Render for RepoLsOutput {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.repos.is_empty() && self.declared.is_empty() {
            return write!(
                f,
                "no repos: declare one in the config (`origin` and `path` under \
                 [repos.<name>]), or add one with `nit repo add <name> <path>`"
            );
        }
        let names = self.repos.iter().map(|r| r.name.len());
        let width = names
            .chain(self.declared.iter().map(|r| r.name.len()))
            .max()
            .unwrap_or(0);
        let mut lines = Vec::new();
        for repo in &self.repos {
            let mut line = format!("{:<width$}  {}", repo.name, repo.path);
            if let Some(origin) = &repo.origin {
                line.push_str(&format!("  ({origin})"));
            }
            if let Some(trouble) = &repo.trouble {
                line.push_str(&format!("\n{:width$}  {trouble}", ""));
            }
            lines.push(line);
        }
        for repo in &self.declared {
            let standing = match &repo.standing {
                Standing::Waiting => "not looked at yet".to_string(),
                Standing::Cloning => format!("cloning {}", repo.origin),
                Standing::Refused { why } => format!("refused: {why}"),
            };
            lines.push(format!(
                "{:<width$}  {}  ({})\n{:width$}  {standing}",
                repo.name, repo.path, repo.origin, ""
            ));
        }
        write!(f, "{}", lines.join("\n"))
    }
}

impl Op for Ls {
    type Context = Ctx;
    type Error = ServerError;
    type Output = Output<RepoLsOutput>;

    fn build_context(&self, app: AppCtx) -> Result<Ctx, ServerError> {
        Ok(Ctx::connect(app)?)
    }

    fn run(&self, ctx: Ctx) -> Result<Self::Output, ServerError> {
        Ok(Output(ctx.client.call(&RepoLs {})?))
    }
}
