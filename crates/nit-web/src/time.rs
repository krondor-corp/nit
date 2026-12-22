//! When something happened, said the way a person reads it: `3m ago`.

/// `then` (RFC 3339) as how long before `now`, both in milliseconds
/// since the epoch as the browser counts them.
pub fn ago_between(then_ms: f64, now_ms: f64) -> String {
    let seconds = ((now_ms - then_ms) / 1000.0).max(0.0) as u64;
    match seconds {
        0..=59 => "just now".into(),
        60..=3599 => format!("{}m ago", seconds / 60),
        3600..=86_399 => format!("{}h ago", seconds / 3600),
        _ => format!("{}d ago", seconds / 86_400),
    }
}

/// `then`, an RFC 3339 time, as how long ago it was; as written if the
/// browser can't read it.
pub fn ago(then: &str) -> String {
    let parsed = js_sys::Date::parse(then);
    if parsed.is_nan() {
        return then.to_string();
    }
    ago_between(parsed, js_sys::Date::now())
}

/// How many seconds since `then`, an RFC 3339 time; `None` if the
/// browser can't read it.
pub fn since(then: &str) -> Option<u64> {
    let then = js_sys::Date::parse(then);
    (!then.is_nan()).then(|| ((js_sys::Date::now() - then) / 1000.0).max(0.0) as u64)
}

/// `40s`, `3m`, `2h`.
pub fn for_how_long(seconds: u64) -> String {
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m", seconds / 60),
        _ => format!("{}h", seconds / 3600),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_things_are_said_in_the_largest_whole_unit() {
        let now = 10_000_000_000.0;
        assert_eq!(ago_between(now - 5_000.0, now), "just now");
        assert_eq!(ago_between(now - 125_000.0, now), "2m ago");
        assert_eq!(ago_between(now - 3.0 * 3_600_000.0, now), "3h ago");
        assert_eq!(ago_between(now - 50.0 * 3_600_000.0, now), "2d ago");
        // A clock a little behind says nothing odd.
        assert_eq!(ago_between(now + 1_000.0, now), "just now");
    }
}
