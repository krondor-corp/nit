//! `/mcp` — the Model Context Protocol transport: the catalogued
//! procedures, offered to agents as tools.

mod handler;
mod server;

use axum::routing::post;
use axum::Router;

use crate::state::AppState;

pub use server::McpServer;

pub fn router() -> Router<AppState> {
    Router::new().route("/", post(handler::handler))
}
