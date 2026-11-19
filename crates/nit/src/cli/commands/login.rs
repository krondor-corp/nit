//! `nit login` — save a server and an API key for it.
//!
//! Keys are made on the server (`nit-server key create <workspace>`), not
//! here. This takes one — from `--api-key` / `NIT_API_KEY`, piped on
//! stdin, or typed at a prompt that doesn't echo — checks the server
//! accepts it, and saves it.

use std::io::{self, IsTerminal};

use clap::Args;
use nit_api::auth::WhoAmI;

use crate::cli::client::{Client, ClientError};
use crate::cli::config::{self, Config, ConfigError};
use crate::cli::ctx::{Ctx, CtxError};
use crate::cli::op::{NoOutput, Op};
use crate::cli::ui;

#[derive(Args)]
pub struct Login {}

#[derive(Debug, thiserror::Error)]
pub enum LoginError {
    #[error(transparent)]
    Ctx(#[from] CtxError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("could not read the key: {0}")]
    Read(#[source] io::Error),
    #[error("no key given: make one on the server with `nit-server key create <workspace>`")]
    NoKey,
    #[error("{0} did not accept that key: check it, or make one with `nit-server key create <workspace>`")]
    Rejected(String),
}

impl Op for Login {
    type Output = NoOutput;
    type Error = LoginError;

    fn run(&self, ctx: &Ctx) -> Result<NoOutput, LoginError> {
        let server = ctx.server()?;
        let key = match ctx.given_api_key() {
            Some(key) => key.to_string(),
            None => read_key(server)?,
        };

        // Nothing is saved until the server has accepted the key.
        let client = Client::new(server, Some(key.clone()));
        let me = client.call(&WhoAmI {}).map_err(|e| match e {
            ClientError::Unauthorized(server) => LoginError::Rejected(server),
            other => LoginError::Client(other),
        })?;
        let path = config::save(&Config {
            server: Some(client.server().to_string()),
            api_key: Some(key),
        })?;
        ui::success(&format!(
            "logged in to {} with the key \"{}\", in the workspace {}",
            client.server(),
            me.api_key,
            ui::highlight(&me.workspace),
        ));
        ui::progress(&format!("saved to {}", path.display()));
        Ok(NoOutput)
    }
}

/// The key, from stdin when it is piped, else from a prompt that doesn't
/// echo.
fn read_key(server: &str) -> Result<String, LoginError> {
    let stdin = io::stdin();
    let raw = if stdin.is_terminal() {
        rpassword::prompt_password(format!("API key for {server}: ")).map_err(LoginError::Read)?
    } else {
        let mut line = String::new();
        stdin.read_line(&mut line).map_err(LoginError::Read)?;
        line
    };
    let key = raw.trim();
    if key.is_empty() {
        return Err(LoginError::NoKey);
    }
    Ok(key.to_string())
}
