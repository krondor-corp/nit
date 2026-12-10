//! [`Browser`] — how a link reaches the browser of the person at the
//! terminal, which need not be the machine nit runs on. Read from the
//! environment the TUI or `nit web` was started in, once.

use std::env;

/// The way to open a link here, if there is one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Browser {
    /// `$BROWSER`: the program (and its arguments) the account named.
    /// A Rex terminal sets it to `rex-open`; over ssh you may set it
    /// yourself. An argument `%s` is the link; with none, it goes last.
    Named(Vec<String>),
    /// In a Rex block: `rex open`, on the Rex client's machine.
    Rex,
    /// macOS's `open`.
    Mac,
    /// `xdg-open`, on a Linux desktop (a display to open it on).
    Xdg,
}

impl Browser {
    /// The browser this process can reach, by its environment: none
    /// when there is nowhere to open a link (ssh with no `$BROWSER`).
    pub fn here() -> Option<Self> {
        Self::from_env(|name| env::var(name).ok(), cfg!(target_os = "macos"))
    }

    /// The browser `var` describes, in order of how directly it reaches
    /// the person: what they named, then the multiplexer's own, then the
    /// desktop's.
    pub fn from_env(var: impl Fn(&str) -> Option<String>, mac: bool) -> Option<Self> {
        let set = |name: &str| var(name).filter(|value| !value.trim().is_empty());
        // `$BROWSER` may list several, `:` between them: the first.
        let named = set("BROWSER").and_then(|value| {
            let first = value.split(':').find(|one| !one.trim().is_empty())?;
            Some(first.split_whitespace().map(String::from).collect())
        });
        if let Some(named) = named {
            return Some(Self::Named(named));
        }
        if set("REX_BLOCK").is_some() {
            return Some(Self::Rex);
        }
        if mac {
            return Some(Self::Mac);
        }
        if set("DISPLAY").is_some() || set("WAYLAND_DISPLAY").is_some() {
            return Some(Self::Xdg);
        }
        None
    }

    /// The command that opens `url`.
    pub fn command(&self, url: &str) -> Vec<String> {
        let fixed = |words: &[&str]| -> Vec<String> {
            words
                .iter()
                .map(|word| word.to_string())
                .chain([url.to_string()])
                .collect()
        };
        match self {
            Self::Named(words) if words.iter().any(|word| word.contains("%s")) => {
                words.iter().map(|word| word.replace("%s", url)).collect()
            }
            Self::Named(words) => words.iter().cloned().chain([url.to_string()]).collect(),
            Self::Rex => fixed(&["rex", "open"]),
            Self::Mac => fixed(&["open"]),
            Self::Xdg => fixed(&["xdg-open"]),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    const URL: &str = "https://github.com/k/app/pull/3";

    fn browser(vars: &[(&str, &str)], mac: bool) -> Option<Browser> {
        let vars: HashMap<String, String> = vars
            .iter()
            .map(|(name, value)| (name.to_string(), value.to_string()))
            .collect();
        Browser::from_env(|name| vars.get(name).cloned(), mac)
    }

    fn opens_with(vars: &[(&str, &str)], mac: bool) -> Option<Vec<String>> {
        browser(vars, mac).map(|browser| browser.command(URL))
    }

    #[test]
    fn the_browser_you_named_comes_first_even_in_rex_and_on_a_desktop() {
        let vars = [
            ("BROWSER", "rex-open"),
            ("REX_BLOCK", "b1"),
            ("DISPLAY", ":0"),
        ];
        assert_eq!(
            opens_with(&vars, false),
            Some(vec!["rex-open".to_string(), URL.to_string()])
        );
    }

    #[test]
    fn a_named_browser_takes_the_link_where_it_says_and_only_the_first_of_a_list() {
        assert_eq!(
            opens_with(&[("BROWSER", "firefox --new-tab %s:chromium")], false),
            Some(vec![
                "firefox".to_string(),
                "--new-tab".to_string(),
                URL.to_string()
            ])
        );
    }

    #[test]
    fn in_rex_with_no_browser_named_the_link_opens_on_the_rex_client() {
        assert_eq!(
            opens_with(&[("REX_BLOCK", "b1"), ("DISPLAY", ":0")], false),
            Some(vec!["rex".to_string(), "open".to_string(), URL.to_string()])
        );
    }

    #[test]
    fn a_desktop_opens_it_itself() {
        assert_eq!(browser(&[], true), Some(Browser::Mac));
        assert_eq!(
            browser(&[("WAYLAND_DISPLAY", "wayland-0")], false),
            Some(Browser::Xdg)
        );
    }

    #[test]
    fn over_ssh_with_nothing_named_there_is_no_browser() {
        assert_eq!(
            browser(&[("SSH_CONNECTION", "1 2 3 4"), ("BROWSER", " ")], false),
            None
        );
    }
}
