//! App-level utilities: no UI, no server calls.

pub mod markdown;

use web_sys::{Storage, Window};

fn window() -> Option<Window> {
    web_sys::window()
}

pub fn local_storage() -> Option<Storage> {
    window()?.local_storage().ok().flatten()
}

/// This page's origin: `https://nit.example.com`.
pub fn origin() -> String {
    window()
        .and_then(|w| w.location().origin().ok())
        .unwrap_or_default()
}

/// Leave for the sign-in chooser, coming back to this page afterwards.
pub fn go_sign_in() {
    let Some(window) = window() else {
        return;
    };
    let location = window.location();
    let here = format!(
        "{}{}",
        location.pathname().unwrap_or_default(),
        location.search().unwrap_or_default()
    );
    let next = String::from(js_sys::encode_uri_component(&here));
    let _ = location.set_href(&format!("/auth/login?next={next}"));
}

/// Ask a yes/no question with the browser's own dialog.
pub fn confirm(question: &str) -> bool {
    window()
        .and_then(|w| w.confirm_with_message(question).ok())
        .unwrap_or(false)
}

/// `812 B`, `3.4 KB`, `1.0 MB`.
pub fn size(bytes: i64) -> String {
    const KB: f64 = 1024.0;
    let b = bytes as f64;
    if b < KB {
        format!("{bytes} B")
    } else if b < KB * KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{:.1} MB", b / (KB * KB))
    }
}

/// `2026-11-17T18:01:08Z` → `2026-11-17 18:01`.
pub fn short_time(rfc3339: &str) -> String {
    rfc3339
        .get(..16)
        .map(|s| s.replace('T', " "))
        .unwrap_or_else(|| rfc3339.to_string())
}

/// Tags as typed (separated by spaces or commas) → a list.
pub fn parse_tags(typed: &str) -> Vec<String> {
    typed
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|t| !t.is_empty())
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_at_a_glance() {
        assert_eq!(size(0), "0 B");
        assert_eq!(size(812), "812 B");
        assert_eq!(size(3482), "3.4 KB");
        assert_eq!(size(1024 * 1024), "1.0 MB");
    }

    #[test]
    fn a_timestamp_shortens_to_the_minute() {
        assert_eq!(short_time("2026-11-17T18:01:08Z"), "2026-11-17 18:01");
        assert_eq!(short_time("odd"), "odd");
    }

    #[test]
    fn tags_can_be_typed_with_spaces_or_commas() {
        assert_eq!(parse_tags("skill lang/rust"), ["skill", "lang/rust"]);
        assert_eq!(parse_tags(" note,  draft ,"), ["note", "draft"]);
        assert!(parse_tags("  ").is_empty());
    }
}
