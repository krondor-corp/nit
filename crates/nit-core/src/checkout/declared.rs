//! A repo the config declares: what is at its path, and cloning it there
//! when nothing is.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::{Checkout, CheckoutError};
use crate::git::git;
use crate::names::Origin;

/// What is at the path a declared repo names.
#[derive(Debug)]
pub enum Found {
    /// A checkout of the repo, at its root.
    Repo(Checkout),
    /// Nothing: it is to be cloned there.
    Nothing,
    /// Something else, which nit leaves alone: why it is not the repo.
    Else(String),
}

impl Checkout {
    /// What is at `path`: a checkout whose `origin` remote is `origin`,
    /// nothing, or something else. Only looks.
    pub fn look(origin: &Origin, path: &Path) -> Found {
        let shown = path.display();
        match fs::symlink_metadata(path) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Found::Nothing,
            Err(e) => return Found::Else(format!("{shown} could not be read: {e}")),
            Ok(_) if !path.is_dir() => {
                return Found::Else(format!("{shown} is a file, not a checkout"))
            }
            Ok(_) => {}
        }
        let checkout = match Checkout::discover(path) {
            Ok(checkout) => checkout,
            Err(CheckoutError::NotARepo(_)) => {
                return Found::Else(format!("{shown} is not a git checkout"))
            }
            Err(e) => return Found::Else(e.to_string()),
        };
        let same = |a: &Path, b: &Path| match (fs::canonicalize(a), fs::canonicalize(b)) {
            (Ok(a), Ok(b)) => a == b,
            _ => false,
        };
        if !same(checkout.root(), path) {
            return Found::Else(format!(
                "{shown} is inside the checkout at {}, not a checkout of its own",
                checkout.root().display()
            ));
        }
        let Ok(url) = git(checkout.root(), &["remote", "get-url", "origin"]) else {
            return Found::Else(format!(
                "{shown} has no `origin` remote, so is not {origin}"
            ));
        };
        match Origin::parse(&url) {
            Ok(there) if &there == origin => Found::Repo(checkout),
            _ => Found::Else(format!("{shown} is a checkout of {url}, not {origin}")),
        }
    }

    /// Clone `origin` to `path`, where nothing is: with `gh` for a repo
    /// on GitHub (the account's own login), else with git. It is cloned
    /// beside `path` first and moved there whole, so a clone cut short
    /// never leaves a checkout that looks like the repo.
    pub fn clone(origin: &Origin, path: &Path) -> Result<Checkout, CheckoutError> {
        let io = |path: &Path| {
            let path = path.to_path_buf();
            move |error| CheckoutError::Io { path, error }
        };
        let parent = path.parent().ok_or_else(|| CheckoutError::Io {
            path: path.to_path_buf(),
            error: ErrorKind::InvalidInput.into(),
        })?;
        fs::create_dir_all(parent).map_err(io(parent))?;
        let partial = partial(path);
        // Only ever nit's own: what a clone cut short left.
        if partial.exists() {
            fs::remove_dir_all(&partial).map_err(io(&partial))?;
        }
        let target = partial.to_string_lossy();
        let mut command = match origin.github() {
            Some(repo) => {
                let mut gh = Command::new("gh");
                gh.args(["repo", "clone", repo, &target, "--", "--quiet"]);
                gh
            }
            None => {
                let mut git = Command::new("git");
                git.args(["clone", "--quiet", &origin.url(), &target]);
                git
            }
        };
        // A daemon has no terminal to be asked for a password on.
        command.env("GIT_TERMINAL_PROMPT", "0");
        let output = command.output().map_err(|e| CheckoutError::Clone {
            origin: origin.to_string(),
            why: e.to_string(),
        })?;
        if !output.status.success() {
            // Whatever it got as far as is of no use.
            let _ = fs::remove_dir_all(&partial);
            return Err(CheckoutError::Clone {
                origin: origin.to_string(),
                why: String::from_utf8_lossy(&output.stderr).trim().to_string(),
            });
        }
        fs::rename(&partial, path).map_err(io(path))?;
        Checkout::discover(path)
    }
}

/// Where `path` is cloned before it is moved there: beside it, hidden.
fn partial(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    path.with_file_name(format!(".{name}.nit-cloning"))
}
