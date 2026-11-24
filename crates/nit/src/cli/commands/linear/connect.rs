//! `nit config linear connect NAME` — the key is read from stdin when piped,
//! else from a prompt that doesn't echo. It is never an argument.

use std::fmt;
use std::io::{self, IsTerminal};

use clap::Args;
use nit_api::linear::{ConnectionInfo, LinearConnect};

use crate::cli::client::ClientError;
use crate::cli::ctx::{Ctx, CtxError};
use crate::cli::op::{Op, Output, Render};

#[derive(Args)]
pub struct Connect {
    /// What to call the connection: a workspace's name, say
    pub name: String,
}

#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    #[error(transparent)]
    Ctx(#[from] CtxError),
    #[error(transparent)]
    Client(#[from] ClientError),
    #[error("could not read the key: {0}")]
    Read(#[source] io::Error),
    #[error("no key given: make one in Linear > Settings > API")]
    NoKey,
}

impl Render for ConnectionInfo {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name)?;
        if let Some(account) = &self.account {
            write!(f, "  {account}")?;
        }
        Ok(())
    }
}

fn read_key(name: &str) -> Result<String, ConnectError> {
    let stdin = io::stdin();
    let raw = if stdin.is_terminal() {
        rpassword::prompt_password(format!("Linear API key for {name}: "))
            .map_err(ConnectError::Read)?
    } else {
        let mut line = String::new();
        stdin.read_line(&mut line).map_err(ConnectError::Read)?;
        line
    };
    let key = raw.trim();
    if key.is_empty() {
        return Err(ConnectError::NoKey);
    }
    Ok(key.to_string())
}

impl Op for Connect {
    type Output = Output<ConnectionInfo>;
    type Error = ConnectError;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, ConnectError> {
        let client = ctx.client()?;
        let api_key = read_key(&self.name)?;
        Ok(Output(client.call(&LinearConnect {
            name: self.name.clone(),
            api_key,
        })?))
    }
}
