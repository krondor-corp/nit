//! When something happened, as the TUI says it: local time, short.

use chrono::{DateTime, Local};

/// `Nov 24 14:03`, in local time; what the daemon said if it isn't
/// RFC 3339.
pub fn when(rfc3339: &str) -> String {
    match DateTime::parse_from_rfc3339(rfc3339) {
        Ok(at) => at.with_timezone(&Local).format("%b %d %H:%M").to_string(),
        Err(_) => rfc3339.to_string(),
    }
}
