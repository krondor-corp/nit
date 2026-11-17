//! Status lines and error chains on stderr. A symbol and color normally;
//! bare text under `--plain`.

use std::error::Error;

use colored::Colorize;

use super::{dim, is_plain};

const SYM_OK: &str = "✓";
const SYM_ARROW: &str = "→";
const SYM_FAIL: &str = "✗";

/// `✓ message` — something finished.
pub fn success(msg: &str) {
    if is_plain() {
        eprintln!("{msg}");
    } else {
        eprintln!("{} {msg}", SYM_OK.green());
    }
}

/// `→ message` — something under way.
pub fn progress(msg: &str) {
    if is_plain() {
        eprintln!("{msg}");
    } else {
        eprintln!("{} {msg}", SYM_ARROW.cyan());
    }
}

/// Print an error and its `source()` chain, one indented cause per line.
pub fn print_error(e: &dyn Error) {
    if is_plain() {
        eprintln!("{e}");
    } else {
        eprintln!("{} {e}", SYM_FAIL.red());
    }
    let mut source = e.source();
    while let Some(cause) = source {
        eprintln!("  {} {cause}", dim("caused by:"));
        source = cause.source();
    }
}
