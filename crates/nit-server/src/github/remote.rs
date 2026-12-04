//! [`Remote`] — the repository on GitHub a checkout's `origin` is.

use std::path::Path;

use nit_core::git::git;

use super::error::{GitHubError, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub owner: String,
    pub name: String,
}

impl Remote {
    /// `origin` of the checkout at `root`. Blocking: runs git.
    pub fn of(root: &Path) -> Result<Self> {
        let url = git(root, &["remote", "get-url", "origin"])
            .map_err(|e| GitHubError::NotGitHub(e.to_string()))?;
        Self::parse(&url).ok_or(GitHubError::NotGitHub(url))
    }

    /// From an ssh or https URL of a repository on github.com.
    pub fn parse(url: &str) -> Option<Self> {
        let path = url
            .trim()
            .strip_prefix("git@github.com:")
            .or_else(|| url.trim().strip_prefix("ssh://git@github.com/"))
            .or_else(|| url.trim().strip_prefix("https://github.com/"))?;
        let path = path.trim_end_matches('/').trim_end_matches(".git");
        let (owner, name) = path.split_once('/')?;
        if owner.is_empty() || name.is_empty() || name.contains('/') {
            return None;
        }
        Some(Self {
            owner: owner.to_string(),
            name: name.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssh_and_https_urls_of_github_name_the_same_repository() {
        let expected = Remote {
            owner: "krondor-corp".into(),
            name: "nit-playground".into(),
        };
        for url in [
            "git@github.com:krondor-corp/nit-playground.git",
            "ssh://git@github.com/krondor-corp/nit-playground",
            "https://github.com/krondor-corp/nit-playground.git",
            "https://github.com/krondor-corp/nit-playground/\n",
        ] {
            assert_eq!(Remote::parse(url).as_ref(), Some(&expected), "{url}");
        }
        assert_eq!(Remote::parse("git@gitlab.com:a/b.git"), None);
        assert_eq!(Remote::parse("https://github.com/only-owner"), None);
    }
}
