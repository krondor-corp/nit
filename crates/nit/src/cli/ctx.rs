//! Per-invocation context: which daemon a command talks to.
//!
//! By default that is this account's own, over its unix socket, with no
//! key; it is started if nothing is answering. `--server` (or
//! `NIT_SERVER`) names another one, by address, and that one wants a key.

use std::path::{Path, PathBuf};

use nit_core::paths;

use crate::cli::client::Client;
use crate::cli::config::{self, Config, ConfigError};
use crate::cli::daemon::{self, StartError};
use crate::cli::Cli;

/// The daemon a command is for.
enum Target {
    /// This account's, on its socket.
    Local(PathBuf),
    /// One at an address.
    Remote(String),
}

pub struct Ctx {
    target: Target,
    /// The key to send: `--api-key` / `NIT_API_KEY`, else, for a remote
    /// daemon, the one saved for it.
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
    #[error("no server: say which with `--server <url>` (or NIT_SERVER)")]
    NoServer,
    #[error("could not work out where the daemon's socket is: set NIT_SOCKET or HOME")]
    NoSocket,
    #[error(transparent)]
    Start(#[from] StartError),
}

impl Ctx {
    /// (clap has already folded the environment into the flags.)
    pub fn load(cli: &Cli) -> Result<Self, CtxError> {
        let saved = config::load()?;
        let given_api_key = cli.api_key.clone();
        let (target, api_key) = match &cli.server {
            Some(server) => {
                let server = server.trim_end_matches('/').to_string();
                let saved_key = saved
                    .api_key
                    .clone()
                    .filter(|_| saved.server.as_deref() == Some(server.as_str()));
                (Target::Remote(server), given_api_key.clone().or(saved_key))
            }
            None => {
                let socket = paths::socket_path().ok_or(CtxError::NoSocket)?;
                (Target::Local(socket), given_api_key.clone())
            }
        };
        Ok(Self {
            target,
            api_key,
            given_api_key,
            saved,
        })
    }

    /// The address of the daemon this command names, when it names one.
    pub fn server(&self) -> Result<&str, CtxError> {
        match &self.target {
            Target::Remote(server) => Ok(server),
            Target::Local(_) => Err(CtxError::NoServer),
        }
    }

    /// This account's socket, when that is what the command is for.
    pub fn socket(&self) -> Option<&Path> {
        match &self.target {
            Target::Local(socket) => Some(socket),
            Target::Remote(_) => None,
        }
    }

    /// The key given on this invocation, ignoring the saved one: what
    /// `nit login` is being asked to save.
    pub fn given_api_key(&self) -> Option<&str> {
        self.given_api_key.as_deref()
    }

    /// The key that would be sent.
    pub fn api_key(&self) -> Option<&str> {
        self.api_key.as_deref()
    }

    /// A client for the daemon. This account's own is started first if
    /// it isn't running.
    pub fn client(&self) -> Result<Client, CtxError> {
        if let Target::Local(socket) = &self.target {
            daemon::ensure(socket)?;
        }
        Ok(self.client_as_is())
    }

    /// A client for the daemon, whether or not anything is answering.
    pub fn client_as_is(&self) -> Client {
        match &self.target {
            Target::Local(socket) => Client::local(socket, self.api_key.clone()),
            Target::Remote(server) => Client::remote(server, self.api_key.clone()),
        }
    }
}
