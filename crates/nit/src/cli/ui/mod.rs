//! CLI output: status lines on stderr, inline color helpers, and the
//! global `--plain` and `--json` switches. Results go to stdout through
//! `op::Output`; everything here is stderr decoration.

use std::sync::atomic::{AtomicBool, Ordering};

pub mod colors;
pub mod output;

pub use colors::{dim, highlight};
pub use output::{print_error, progress, success};

/// When set (`--plain`), every helper emits undecorated text, so status
/// output is safe to capture in scripts.
static PLAIN: AtomicBool = AtomicBool::new(false);
/// When set (`--json`), results print as JSON.
static JSON: AtomicBool = AtomicBool::new(false);

pub fn set_plain(enabled: bool) {
    PLAIN.store(enabled, Ordering::Relaxed);
}

pub fn is_plain() -> bool {
    PLAIN.load(Ordering::Relaxed)
}

pub fn set_json(enabled: bool) {
    JSON.store(enabled, Ordering::Relaxed);
}

pub fn is_json() -> bool {
    JSON.load(Ordering::Relaxed)
}
