//! nit — the command line, and the daemon behind it, in one binary.
//!
//! The binary in `main.rs` is a thin shell over this library, so the
//! tests in `tests/` can build a command's context themselves as well
//! as run the binary.

pub mod browser;
pub mod cli;
pub mod context;
pub mod tui;
pub mod web;
