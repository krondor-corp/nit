//! nit-server — accounts, workspaces, and the procedure surface.
//!
//! One process. Code is organized by **subject** ([`auth`],
//! [`workspaces`], [`docs`]): each subject owns its models and queries. The delivery
//! layer ([`server`]) depends on subjects; subjects never import
//! `server`.
//!
//! * [`config`]: the environment.
//! * [`db`]: the SQLite pool and its migrations.
//! * [`runtime`]: long-running services and graceful shutdown.
//! * [`state`]: the handle every handler shares.
//! * [`server`]: HTTP (`/rpc`, `/mcp`, `/auth/*`) and the procedures
//!   behind it.

pub mod auth;
pub mod config;
pub mod db;
pub mod docs;
pub mod runtime;
pub mod server;
pub mod state;
pub mod workspaces;
