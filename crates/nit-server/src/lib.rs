//! nit-server — workspaces, the keys that act in them, and the procedure
//! surface.
//!
//! One process. Code is organized by **subject** ([`auth`],
//! [`workspaces`], [`docs`], [`repos`], [`workers`]): each subject owns
//! its models and queries. The delivery
//! layer ([`server`]) depends on subjects; subjects never import
//! `server`.
//!
//! * [`admin`]: what the operator runs on the server's machine
//!   (workspaces and keys).
//! * [`config`]: the environment.
//! * [`db`]: the SQLite pool and its migrations.
//! * [`mux`]: what nit asks of a terminal multiplexer.
//! * [`runtime`]: long-running services and graceful shutdown.
//! * [`state`]: the handle every handler shares.
//! * [`server`]: HTTP (`/rpc`, `/mcp`) and the procedures behind it.

pub mod admin;
pub mod auth;
pub mod config;
pub mod db;
pub mod docs;
pub mod mux;
pub mod repos;
pub mod runtime;
pub mod server;
pub mod state;
pub mod workers;
pub mod workspaces;
