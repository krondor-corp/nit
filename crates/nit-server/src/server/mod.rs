//! The delivery layer: HTTP, and the procedures it serves. Subject modules
//! (`auth`, `repos`, `workers`) never import from here.
//!
//! The router is served on a unix socket only the user can open:
//! reaching it is being the user.

pub mod http;
pub mod procedures;

use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use tokio::net::{UnixListener, UnixStream};
use tokio::sync::watch;

use crate::state::AppState;

/// `/rpc`, `/mcp`, `/events` and health on the daemon's unix socket.
pub struct SocketServer;

#[derive(Debug, thiserror::Error)]
pub enum SocketError {
    #[error("a nit daemon is already running for this user ({0})")]
    Running(String),
    #[error("{path}: {error}")]
    Io { path: String, error: io::Error },
}

/// Listen on `path`, readable by this user only. A socket left by a
/// daemon that died is taken over; one a daemon is answering on is not.
pub async fn bind_socket(path: &Path) -> Result<UnixListener, SocketError> {
    let shown = path.display().to_string();
    let io = |error| SocketError::Io {
        path: shown.clone(),
        error,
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
        let path = state.paths.socket().to_path_buf();
        tracing::info!("listening on {}", path.display());
        let changes = state.db.changes().clone();
        let served = axum::serve(listener, http::router(state))
            .with_graceful_shutdown(async move {
                let _ = shutdown_rx.changed().await;
                // Streams of changes never end on their own: ended here,
                // they don't keep the server from stopping.
                changes.close();
            })
            .await;
        if let Err(e) = served {
            tracing::error!("socket server failed: {e}");
        }
        let _ = fs::remove_file(&path);
    }
}
