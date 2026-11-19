//! Per-invocation context: the saved login, and what the flags and
//! environment say over it. Local commands never touch the server half.

use crate::cli::client::Client;
use crate::cli::config::{self, Config, ConfigError};
use crate::cli::Cli;

pub struct Ctx {
    /// `--server` / `NIT_SERVER`, else the saved login's.
    server: Option<String>,
    /// `--api-key` / `NIT_API_KEY`, else the saved login's.
    api_key: Option<String>,
    /// `--api-key` / `NIT_API_KEY` alone.
    given_api_key: Option<String>,
    /// The config file as it is on disk.
    pub saved: Config,
}

#[derive(Debug, thiserror::Error)]
pub enum CtxError {
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error("no server: run `nit login --server <url>` (or set NIT_SERVER)")]
    NoServer,
}

impl Ctx {
    /// Resolve the server and key: flags over environment over the saved
    /// login. (clap has already folded the environment into the flags.)
    pub fn load(cli: &Cli) -> Result<Self, CtxError> {
        let saved = config::load()?;
        Ok(Self {
            server: cli.server.clone().or_else(|| saved.server.clone()),
            api_key: cli.api_key.clone().or_else(|| saved.api_key.clone()),
            given_api_key: cli.api_key.clone(),
            saved,
        })
    }

    /// The configured server's URL.
    pub fn server(&self) -> Result<&str, CtxError> {
        self.server.as_deref().ok_or(CtxError::NoServer)
    }

    /// The key given on this invocation, ignoring the saved one: what
    /// `nit login` is being asked to save.
    pub fn given_api_key(&self) -> Option<&str> {
        self.given_api_key.as_deref()
    }

    /// A client for the configured server, with the key if there is one.
    pub fn client(&self) -> Result<Client, CtxError> {
        Ok(Client::new(self.server()?, self.api_key.clone()))
    }
}
