//! When something happened, as the TUI says it: local time, short; or
//! how long ago.

#[cfg(not(test))]
use chrono::Local;
use chrono::{DateTime, Utc};

/// `Nov 24 14:03`, in local time; what the daemon said if it isn't
/// RFC 3339.
pub fn when(rfc3339: &str) -> String {
    match DateTime::parse_from_rfc3339(rfc3339) {
        Ok(at) => at.with_timezone(&zone()).format("%b %d %H:%M").to_string(),
        Err(_) => rfc3339.to_string(),
    }
}

/// The zone times are said in: yours.
#[cfg(not(test))]
fn zone() -> Local {
    Local
}

/// Under test, UTC: what is drawn must not depend on where it is run.
#[cfg(test)]
fn zone() -> Utc {
    Utc
}

/// `just now`, `5m ago`, `3h ago`, `2d ago`, from `now`.
pub fn ago(rfc3339: &str, now: DateTime<Utc>) -> String {
    let Ok(at) = DateTime::parse_from_rfc3339(rfc3339) else {
        return rfc3339.to_string();
    };
    let seconds = (now - at.with_timezone(&Utc)).num_seconds().max(0);
    match seconds {
        0..60 => "just now".to_string(),
        60..3600 => format!("{}m ago", seconds / 60),
        3600..86400 => format!("{}h ago", seconds / 3600),
        _ => format!("{}d ago", seconds / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn how_long_ago_is_said_in_the_largest_whole_unit() {
        let now: DateTime<Utc> = "2026-12-04T12:00:00Z".parse().unwrap();
        assert_eq!(ago("2026-12-04T11:59:30Z", now), "just now");
        assert_eq!(ago("2026-12-04T11:55:00Z", now), "5m ago");
        assert_eq!(ago("2026-12-04T09:00:00Z", now), "3h ago");
        assert_eq!(ago("2026-12-02T12:00:00Z", now), "2d ago");
    }
}
