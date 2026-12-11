//! [`Origin`] — a repo on its host, as a declared repo names it.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// The host an `owner/name` origin is on.
const GITHUB: &str = "github.com";

/// A repo on its host: `owner/name` on GitHub, or a URL git can clone
/// (`https://host/owner/name.git`, `git@host:owner/name`,
/// `ssh://host/…`, `file:///…`). Two origins are the same repo when they
/// name the same path on the same host, however each is spelled.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Origin {
    raw: String,
    /// The host, lowercase; empty for a `file://` URL.
    host: String,
    /// The repo's path on the host, without a trailing `.git` or `/`.
    path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "`{0}` is not an origin: use `owner/name` on GitHub, or a URL git can clone \
     (`https://host/owner/name`, `git@host:owner/name`)"
)]
pub struct OriginError(String);

impl Origin {
    pub fn parse(raw: &str) -> Result<Self, OriginError> {
        let refused = || OriginError(raw.to_string());
        if raw.trim() != raw || raw.is_empty() {
            return Err(refused());
        }
        let (host, path) = if let Some((scheme, rest)) = raw.split_once("://") {
            if !["https", "http", "ssh", "git", "file"].contains(&scheme) {
                return Err(refused());
            }
            let (authority, path) = rest.split_once('/').ok_or_else(refused)?;
            // `user@host:port`: only the host says where.
            let host = authority.rsplit('@').next().unwrap_or(authority);
            let host = host.split(':').next().unwrap_or(host);
            if scheme != "file" && host.is_empty() {
                return Err(refused());
            }
            (host.to_string(), path.to_string())
        } else if let Some((authority, path)) = raw.split_once(':') {
            // scp-like: `git@host:owner/name`.
            let host = authority.rsplit('@').next().unwrap_or(authority);
            if host.is_empty() || host.contains('/') {
                return Err(refused());
            }
            (host.to_string(), path.to_string())
        } else {
            let mut parts = raw.split('/');
            match (parts.next(), parts.next(), parts.next()) {
                (Some(owner), Some(name), None) if is_part(owner) && is_part(name) => {
                    (GITHUB.to_string(), raw.to_string())
                }
                _ => return Err(refused()),
            }
        };
        let path = path.trim_matches('/');
        let path = path
            .strip_suffix(".git")
            .unwrap_or(path)
            .trim_end_matches('/');
        if path.is_empty() {
            return Err(refused());
        }
        Ok(Self {
            raw: raw.to_string(),
            host: host.to_ascii_lowercase(),
            path: path.to_string(),
        })
    }

    pub fn as_str(&self) -> &str {
        &self.raw
    }

    /// `owner/name`, when the repo is on GitHub: what `gh` clones by.
    pub fn github(&self) -> Option<&str> {
        (self.host == GITHUB).then_some(self.path.as_str())
    }

    /// What `git clone` is given for it.
    pub fn url(&self) -> String {
        if self.raw.contains(':') {
            self.raw.clone()
        } else {
            format!("https://{GITHUB}/{}.git", self.path)
        }
    }
}

fn is_part(raw: &str) -> bool {
    !raw.is_empty()
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

impl PartialEq for Origin {
    /// The same repo. Hosts compare without case, and so do paths: the
    /// hosts nit meets (GitHub's) take a path in any case.
    fn eq(&self, other: &Self) -> bool {
        self.host == other.host && self.path.eq_ignore_ascii_case(&other.path)
    }
}

impl Eq for Origin {}

impl fmt::Display for Origin {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.raw)
    }
}

impl FromStr for Origin {
    type Err = OriginError;

    fn from_str(raw: &str) -> Result<Self, Self::Err> {
        Self::parse(raw)
    }
}

impl TryFrom<String> for Origin {
    type Error = OriginError;

    fn try_from(raw: String) -> Result<Self, Self::Error> {
        Self::parse(&raw)
    }
}

impl From<Origin> for String {
    fn from(origin: Origin) -> Self {
        origin.raw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn origin(raw: &str) -> Origin {
        Origin::parse(raw).unwrap()
    }

    #[test]
    fn one_repo_is_the_same_origin_however_it_is_spelled() {
        let short = origin("krondor-corp/nit");
        for same in [
            "https://github.com/krondor-corp/nit",
            "https://github.com/krondor-corp/nit.git",
            "https://user@GitHub.com/Krondor-Corp/nit/",
            "git@github.com:krondor-corp/nit.git",
            "ssh://git@github.com/krondor-corp/nit",
        ] {
            assert_eq!(origin(same), short, "{same}");
        }
        assert_ne!(origin("krondor-corp/zim"), short);
        assert_ne!(origin("https://gitlab.com/krondor-corp/nit"), short);
        assert_eq!(short.github(), Some("krondor-corp/nit"));
        assert_eq!(short.url(), "https://github.com/krondor-corp/nit.git");
        let local = origin("file:///srv/git/nit.git");
        assert_eq!(local.github(), None);
        assert_eq!(local.url(), "file:///srv/git/nit.git");
    }

    #[test]
    fn what_names_no_repo_is_refused_saying_what_is_allowed() {
        for bad in [
            "",
            "nit",
            "a/b/c",
            " a/b",
            "ftp://host/x",
            "https://host",
            "a b/c",
        ] {
            let error = Origin::parse(bad).unwrap_err().to_string();
            assert!(error.contains("owner/name"), "{bad:?}: {error}");
        }
    }
}
