//! Per-invocation context: this account's daemon, on its unix socket.
//!
//! There is one way in. Reaching the socket is being the account, so a
//! command sends no key. A worker's session is the exception: the daemon
//! gives it a token in `NIT_API_KEY`, so that what it reports is known to
//! be that worker's.

use std::env;
use std::path::{Path, PathBuf};

use nit_core::paths;

use crate::cli::client::Client;
use crate::cli::daemon::{self, StartError};

/// The token a worker's session calls back with. Set by the daemon in
/// the sessions it starts; never set by hand.
const WORKER_TOKEN_ENV: &str = "NIT_API_KEY";

pub struct Ctx {
    socket: PathBuf,
    token: Option<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum CtxError {
    #[error("could not work out where the daemon's socket is: set NIT_SOCKET or HOME")]
    NoSocket,
    #[error(transparent)]
    Start(#[from] StartError),
}

impl Ctx {
    pub fn load() -> Result<Self, CtxError> {
        Ok(Self {
            socket: paths::socket_path().ok_or(CtxError::NoSocket)?,
            token: env::var(WORKER_TOKEN_ENV).ok().filter(|t| !t.is_empty()),
        })
    }

    /// The daemon's socket.
    pub fn socket(&self) -> &Path {
        &self.socket
    }

    /// A client for the daemon, which is started first if it isn't
    /// running.
    pub fn client(&self) -> Result<Client, CtxError> {
        daemon::ensure(&self.socket)?;
        Ok(self.client_as_is())
    }

    /// A client for the daemon, whether or not anything is answering.
    pub fn client_as_is(&self) -> Client {
        Client::local(&self.socket, self.token.clone())
    }
}
