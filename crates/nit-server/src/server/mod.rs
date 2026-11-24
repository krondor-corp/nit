//! The delivery layer: HTTP, and the procedures it serves. Subject modules
//! (`auth`, `repos`, `workers`) never import from here.
//!
//! The same router is served twice. On a unix socket, for the account's
//! own commands: reaching the socket is being the account, so no key is
//! asked for. And, when configured, on a TCP address, where every call
//! carries an API key.

pub mod http;
pub mod procedures;

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tokio::net::{TcpListener, UnixListener, UnixStream};
use tokio::sync::watch;

use crate::runtime::Service;
use crate::state::AppState;

/// `/rpc`, `/mcp` and health on the daemon's unix socket.
pub struct SocketServer;

#[derive(Debug, thiserror::Error)]
pub enum SocketError {
    #[error("a nit daemon is already running for this account ({0})")]
    Running(String),
    #[error("{path}: {source}")]
    Io {
        path: String,
        #[source]
        source: io::Error,
    },
}

/// Listen on `path`, readable by this account only. A socket left by a
/// daemon that died is taken over; one a daemon is answering on is not.
pub async fn bind_socket(path: &Path) -> Result<UnixListener, SocketError> {
    let shown = path.display().to_string();
    let io = |source| SocketError::Io {
        path: shown.clone(),
        source,
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(io)?;
    }
    if path.exists() {
        if UnixStream::connect(path).await.is_ok() {
            return Err(SocketError::Running(shown));
        }
        fs::remove_file(path).map_err(io)?;
    }
    let listener = UnixListener::bind(path).map_err(io)?;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(io)?;
    Ok(listener)
}

impl SocketServer {
    /// Serve on a socket that is already bound, until told to stop.
    pub async fn serve(
        state: AppState,
        listener: UnixListener,
        mut shutdown_rx: watch::Receiver<()>,
    ) {
        let path = state.place.socket.clone();
        tracing::info!("listening on {}", path.display());
        let served = axum::serve(listener, http::local_router(state))
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.changed().await;
            })
            .await;
        if let Err(e) = served {
            tracing::error!("socket server failed: {e}");
        }
        let _ = fs::remove_file(&path);
    }
}

/// The same, on `LISTEN_ADDRESS`, for callers that hold a key.
pub struct HttpServer;

#[async_trait::async_trait]
impl Service for HttpServer {
    type State = AppState;

    const NAME: &'static str = "http";

    async fn run(state: AppState, mut shutdown_rx: watch::Receiver<()>) {
        let Some(address) = state.place.listen_address else {
            return;
        };
        let listener = match TcpListener::bind(address).await {
            Ok(listener) => listener,
            Err(e) => {
                tracing::error!("could not listen on {address}: {e}");
                return;
            }
        };
        tracing::info!("listening on {address}");
        let served = axum::serve(listener, http::router(state))
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.changed().await;
            })
            .await;
        if let Err(e) = served {
            tracing::error!("http server failed: {e}");
        }
    }
}
