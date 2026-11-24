//! nit API — the shared wire shapes for the RPC (`/rpc`) and MCP (`/mcp`)
//! surfaces.
//!
//! Each procedure's typed input and output live here, so the server
//! (`nit-server`, which executes procedures) and its clients (the `nit` CLI)
//! depend on one type-checked contract. This crate carries no execution
//! logic and nothing of the server's state — only data shapes.
//!
//! One file per method: `auth/whoami.rs` holds `whoami`'s name, input and
//! output.

pub mod agents;
pub mod auth;
pub mod briefing;
pub mod keys;
pub mod linear;
pub mod pickup;
pub mod repos;
pub mod server;
pub mod workers;
pub mod worktrees;

use schemars::JsonSchema;
use serde::{de::DeserializeOwned, Serialize};

/// A wire method, implemented ON its input struct: the op's params, its
/// JSON-RPC name, and its output type are one compile-time contract. The
/// server implements `Procedure` (execution) on the same type; clients call
/// it directly — `client.call(&WhoAmI {}) -> WhoAmIOutput`.
///
/// NOTE(canonical): every operation a client can ask the server for is a
/// `Method` here plus a `Procedure` in `nit-server`. Don't add a bespoke
/// HTTP endpoint for something a procedure can do.
pub trait Method: Serialize + DeserializeOwned + Send {
    const NAME: &'static str;
    type Output: Serialize + DeserializeOwned + Send + JsonSchema;
}
