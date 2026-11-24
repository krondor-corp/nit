//! nit-server — repos, the workers spawned in them, and the procedure
//! surface. One nit serves the one OS account it runs as.
//!
//! One process. Code is organized by **subject** ([`auth`],
//! [`repos`], [`worktrees`]): each subject owns
//! its models and queries. The delivery
//! layer ([`server`]) depends on subjects; subjects never import
//! `server`.
//!
//! * [`admin`]: minting and revoking keys, on nit's own machine.
//! * [`briefing`]: what every worker's agent is told first.
//! * [`config`]: the environment.
//! * [`daemon`]: running it.
//! * [`db`]: the SQLite pool and its migrations.
//! * [`linear`]: issues, and the documents they link to.
//! * [`pickup`]: taking issues on without being asked.
//! * [`mux`]: what nit asks of a terminal multiplexer.
//! * [`runtime`]: long-running services and graceful shutdown.
//! * [`state`]: the handle every handler shares.
//! * [`server`]: HTTP (`/rpc`, `/mcp`) and the procedures behind it.

pub mod admin;
pub mod auth;
pub mod briefing;
pub mod config;
pub mod daemon;
pub mod db;
pub mod linear;
pub mod mux;
pub mod pickup;
pub mod repos;
pub mod runtime;
pub mod server;
pub mod state;
pub mod worktrees;
