//! nit-server — repos, the workers spawned in them, and the procedure
//! surface. One nit serves the one OS user it runs as.
//!
//! One process. Code is organized by **subject** ([`linear`],
//! [`repos`], [`threads`], [`worktrees`]): each subject owns
//! its models and queries. The delivery
//! layer ([`server`]) depends on subjects; subjects never import
//! `server`.
//!
//! * [`environment`]: what the daemon is started with.
//! * [`daemon`]: running it.
//! * [`database`]: the connection, and how a model's fields are typed in it.
//! * [`changes`]: what has changed, said to `GET /events`.
//! * [`issues`]: ending a worker whose Linear issue is closed; [`prs`]:
//!   watching its PR.
//! * [`linear`]: issues, and the documents they link to.
//! * [`pickup`]: taking issues on without being asked.
//! * [`mux`]: what nit asks of a terminal multiplexer.
//! * [`runtime`]: long-running services and graceful shutdown.
//! * [`tasks`]: background jobs; [`scheduler`]: when the periodic ones run.
//! * [`steps`]: what a worker's agent did, kept for good.
//! * [`state`]: the handle every handler shares.
//! * [`server`]: HTTP (`/rpc`, `/mcp`) and the procedures behind it.

pub mod changes;
pub mod daemon;
pub mod database;
pub mod environment;
pub mod github;
pub mod issues;
pub mod linear;
pub mod mux;
pub mod outbox;
pub mod pickup;
pub mod prs;
pub mod repos;
pub mod runtime;
pub mod scheduler;
pub mod schedules;
pub mod server;
pub mod skills;
pub mod state;
pub mod steps;
pub mod tasks;
pub mod telegram;
pub mod threads;
pub mod worktrees;
