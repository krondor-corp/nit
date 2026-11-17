//! The delivery layer: HTTP, and the procedures it serves. Subject modules
//! (`auth`, `workspaces`) never import from here.

pub mod http;
pub mod procedures;

use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::runtime::Service;
use crate::state::AppState;

/// The HTTP server: `/rpc`, `/mcp`, `/auth/*` and health, on
/// `LISTEN_ADDRESS`.
pub struct HttpServer;

#[async_trait::async_trait]
impl Service for HttpServer {
    type State = AppState;

    const NAME: &'static str = "http";

    async fn run(state: AppState, mut shutdown_rx: watch::Receiver<()>) {
        let address = state.listen_address;
        let listener = match TcpListener::bind(address).await {
            Ok(listener) => listener,
            Err(e) => {
                tracing::error!("could not listen on {address}: {e}");
                return;
            }
        };
        tracing::info!("listening on {address} ({})", state.auth.host_name);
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
