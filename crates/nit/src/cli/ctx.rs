//! Per-invocation context: this account's daemon, on its unix socket.
//! Reaching the socket is being the account; there is nothing else to
//! say who is calling.

use std::path::{Path, PathBuf};

use nit_core::paths;

use crate::cli::client::Client;
use crate::cli::daemon::{self, StartError};

pub struct Ctx {
    socket: PathBuf,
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
        Client::new(&self.socket)
    }
}
