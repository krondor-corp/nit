//! Inline color helpers for styled values in status lines. Each is a no-op
//! under `--plain`.

use colored::Colorize;

use super::is_plain;

/// Highlight a value: paths, codes, URLs.
pub fn highlight(s: &str) -> String {
    if is_plain() {
        s.to_string()
    } else {
        s.cyan().to_string()
    }
}

/// Dimmed secondary text.
pub fn dim(s: &str) -> String {
    if is_plain() {
        s.to_string()
    } else {
        s.dimmed().to_string()
    }
}
