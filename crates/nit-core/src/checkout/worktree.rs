//! A checkout's worktrees, under `<root>/.nit/<branch>`: adding, listing
//! and removing them.
//!
//! A worktree is a second checkout of the same repository on its own
//! branch, so several lines of work (yours, or an agent's) sit side by side
//! without stashing. nit keeps them all in one ignored directory at the
//! repo's root.
//!
//! NOTE(canonical): this is the one place worktrees are made and set up.
//! Setup (copying files, `on_create`) is [`Checkout::add_worktree`]'s,
//! and [`Checkout::resume_worktree`]'s for one whose setup was cut short.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::setup::Setup;
use super::{Checkout, WORKTREES_DIR};
use crate::git::{git, git_ok, GitError};
use crate::names::Branch;

#[derive(Debug, thiserror::Error)]
pub enum CheckoutError {
    #[error("{0} is not inside a git repository")]
    NotARepo(PathBuf),
    #[error("{0} is a bare repository: nit needs a checkout to put worktrees beside")]
    Bare(PathBuf),
    #[error("'{0}' is not a valid branch name")]
    InvalidBranch(String),
    #[error("a worktree for '{branch}' already exists at {path}")]
    AlreadyExists { branch: String, path: PathBuf },
    #[error("'{branch}' is already checked out at {path}")]
    CheckedOutElsewhere { branch: String, path: PathBuf },
    #[error("no nit worktree for '{0}'")]
    NotFound(String),
    #[error("{0} is the repo's main checkout: nit works only in a worktree of its own")]
    MainCheckout(PathBuf),
    #[error("{0} has a detached HEAD: a worker is on a branch, so check one out there first")]
    Detached(PathBuf),
    #[error("base '{0}' does not exist: pass --base, or set the repo's `base` in the config")]
    UnknownBase(String),
    #[error("{path}: {error}")]
    Io { path: PathBuf, error: io::Error },
    #[error("could not clone {origin}: {why}")]
    Clone { origin: String, why: String },
    /// The worktree exists but its setup did not finish. It is left in
    /// place so the failure can be looked at; `nit worktree remove` clears it.
    #[error("on_create failed ({status}) in {path} — the worktree is kept; fix it there or remove it\n{output}")]
    OnCreate {
        path: PathBuf,
        status: String,
        output: String,
    },
    #[error(transparent)]
    Git(#[from] GitError),
}

/// A checkout of the repository: the main one, or a worktree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GitWorktree {
    pub path: PathBuf,
    /// The branch checked out there; `None` when its HEAD is detached.
    pub branch: Option<String>,
    /// The commit it is on, abbreviated.
    pub head: String,
    /// Whether nit made it (it lives under `.nit/`). One made elsewhere
    /// is nit's only once it is given to nit (`nit worktree attach`); the
    /// main checkout never is.
    pub managed: bool,
}

/// Where a new worktree's branch came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Source {
    /// The branch already existed here.
    Local,
    /// It existed on the remote; the new local branch tracks it.
    Remote(String),
    /// A new branch, forked from this base.
    New(String),
}

#[derive(Debug, Clone, Default)]
pub struct CreateOptions {
    /// What a new branch forks from, over the setup's and the default.
    /// Ignored when the branch already exists.
    pub base: Option<String>,
    /// The repo's setup: its base, files to copy, `on_create`.
    pub setup: Setup,
    /// Skip the copy and `on_create` steps.
    pub no_setup: bool,
}

/// A worktree nit did not make, found at a path: see
/// [`Checkout::worktree_at`].
#[derive(Debug, Clone)]
pub struct Stray {
    /// The repo it is a worktree of.
    pub checkout: Checkout,
    /// Its top directory.
    pub path: PathBuf,
    pub branch: Branch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Created {
    pub path: PathBuf,
    pub branch: String,
    pub source: Source,
}

impl Checkout {
    /// Create a worktree for `branch` and set it up.
    ///
    /// The branch is, in order: the local branch of that name; the remote's
    /// (`origin/<branch>`, tracked by a new local branch); or a new branch
    /// forked from the base — `options.base`, else the setup's
    /// `base`, else the remote's default branch, else the main checkout's.
    pub fn add_worktree(
        &self,
        branch: &Branch,
        options: &CreateOptions,
    ) -> Result<Created, CheckoutError> {
        let branch = branch.as_str();
        if !git_ok(self.root(), &["check-ref-format", "--branch", branch]) {
            return Err(CheckoutError::InvalidBranch(branch.to_string()));
        }
        let path = self.worktrees_dir().join(branch);
        if let Some(existing) = self
            .worktrees()?
            .into_iter()
            .find(|w| w.branch.as_deref() == Some(branch))
        {
            return Err(if existing.managed {
                CheckoutError::AlreadyExists {
                    branch: branch.to_string(),
                    path: existing.path,
                }
            } else {
                CheckoutError::CheckedOutElsewhere {
                    branch: branch.to_string(),
                    path: existing.path,
                }
            });
        }
        if path.exists() {
            return Err(CheckoutError::AlreadyExists {
                branch: branch.to_string(),
                path,
            });
        }

        self.exclude(&format!("/{WORKTREES_DIR}/"))?;
        let target = path.to_string_lossy().to_string();

        let source = if self.ref_exists(&format!("refs/heads/{branch}")) {
            self.git(&["worktree", "add", &target, branch])?;
            Source::Local
        } else if self.ref_exists(&format!("refs/remotes/origin/{branch}")) {
            let remote = format!("origin/{branch}");
            self.git(&["worktree", "add", "--track", "-b", branch, &target, &remote])?;
            Source::Remote(remote)
        } else {
            let base = self.base(options.base.as_deref().or(options.setup.base.as_deref()));
            if !git_ok(
                self.root(),
                &[
                    "rev-parse",
                    "--verify",
                    "--quiet",
                    &format!("{base}^{{commit}}"),
                ],
            ) {
                return Err(CheckoutError::UnknownBase(base));
            }
            // `--no-track`: a new branch forked from `origin/main` is not a
            // branch *of* `origin/main`; pushing it should not target main.
            self.git(&[
                "worktree",
                "add",
                "--no-track",
                "-b",
                branch,
                &target,
                &base,
            ])?;
            Source::New(base)
        };

        if !options.no_setup {
            self.set_up(&path, &options.setup)?;
        }

        Ok(Created {
            path,
            branch: branch.to_string(),
            source,
        })
    }

    /// Finish the worktree for `branch` that a setup cut short left: the
    /// checkout is there, and its setup is run again from the start (it
    /// is not known how far it got), so `on_create` should be safe to
    /// repeat. With no worktree there yet, this is [`Self::add_worktree`].
    ///
    /// Only for a worktree the caller knows it was making: one made by
    /// hand under `.nit/` would be taken over.
    pub fn resume_worktree(
        &self,
        branch: &Branch,
        options: &CreateOptions,
    ) -> Result<Created, CheckoutError> {
        let existing = match self.find_worktree(branch.as_str()) {
            Ok(existing) => existing,
            Err(CheckoutError::NotFound(_)) => return self.add_worktree(branch, options),
            Err(e) => return Err(e),
        };
        if !options.no_setup {
            self.set_up(&existing.path, &options.setup)?;
        }
        Ok(Created {
            path: existing.path,
            branch: branch.to_string(),
            source: Source::Local,
        })
    }

    /// The setup a new worktree gets: files copied in, then `on_create`.
    fn set_up(&self, worktree: &Path, setup: &Setup) -> Result<(), CheckoutError> {
        self.copy_files(worktree, &setup.copy)?;
        if let Some(command) = &setup.on_create {
            Self::on_create(worktree, command)?;
        }
        Ok(())
    }

    /// Every checkout of the repository, the main one first.
    pub fn worktrees(&self) -> Result<Vec<GitWorktree>, CheckoutError> {
        let managed_root = self.worktrees_dir();
        let out = self.git(&["worktree", "list", "--porcelain"])?;
        let mut worktrees = Vec::new();
        for block in out.split("\n\n") {
            let mut path = None;
            let mut head = String::new();
            let mut branch = None;
            for line in block.lines() {
                if let Some(p) = line.strip_prefix("worktree ") {
                    path = Some(PathBuf::from(p));
                } else if let Some(h) = line.strip_prefix("HEAD ") {
                    head = h.chars().take(8).collect();
                } else if let Some(b) = line.strip_prefix("branch ") {
                    branch = Some(b.strip_prefix("refs/heads/").unwrap_or(b).to_string());
                }
            }
            if let Some(path) = path {
                let managed = path.starts_with(&managed_root);
                worktrees.push(GitWorktree {
                    path,
                    branch,
                    head,
                    managed,
                });
            }
        }
        Ok(worktrees)
    }

    /// The worktree at `dir`, made outside nit, as it would be given to
    /// it: its repo, where its top is, and its branch. Refused: a
    /// directory in no repo, the repo's main checkout (nit removes a
    /// worktree when its work ends, and never a checkout), and a detached
    /// HEAD.
    pub fn worktree_at(dir: &Path) -> Result<Stray, CheckoutError> {
        let checkout = Self::discover(dir)?;
        let top = PathBuf::from(git(dir, &["rev-parse", "--show-toplevel"])?);
        let main = match (fs::canonicalize(&top), fs::canonicalize(checkout.root())) {
            (Ok(top), Ok(root)) => top == root,
            _ => top == checkout.root(),
        };
        if main {
            return Err(CheckoutError::MainCheckout(top));
        }
        let Ok(name) = git(dir, &["symbolic-ref", "--short", "-q", "HEAD"]) else {
            return Err(CheckoutError::Detached(top));
        };
        let branch = Branch::parse(&name).map_err(|_| CheckoutError::InvalidBranch(name))?;
        Ok(Stray {
            checkout,
            path: top,
            branch,
        })
    }

    /// The worktree for `branch`: one nit made, or one it was given.
    /// Never the main checkout, which git lists first.
    fn find_worktree(&self, branch: &str) -> Result<GitWorktree, CheckoutError> {
        self.worktrees()?
            .into_iter()
            .skip(1)
            .find(|w| w.branch.as_deref() == Some(branch))
            .ok_or_else(|| CheckoutError::NotFound(branch.to_string()))
    }

    /// Whether `branch`'s worktree has uncommitted or untracked changes:
    /// what [`Self::remove_worktree`] is refused over. One that is gone
    /// has none.
    pub fn has_changes(&self, branch: &Branch) -> Result<bool, CheckoutError> {
        let worktree = match self.find_worktree(branch.as_str()) {
            Ok(worktree) if worktree.path.exists() => worktree,
            Ok(_) | Err(CheckoutError::NotFound(_)) => return Ok(false),
            Err(e) => return Err(e),
        };
        Ok(!git(&worktree.path, &["status", "--porcelain"])?.is_empty())
    }

    /// Delete the local branch, merged or not: for work that has landed.
    pub fn delete_branch(&self, branch: &Branch) -> Result<(), CheckoutError> {
        self.git(&["branch", "-D", branch.as_str()])?;
        Ok(())
    }

    /// Remove `branch`'s worktree. The branch itself is kept. git refuses a
    /// worktree with uncommitted or untracked changes unless `force`.
    pub fn remove_worktree(
        &self,
        branch: &Branch,
        force: bool,
    ) -> Result<GitWorktree, CheckoutError> {
        let branch = branch.as_str();
        let worktree = self.find_worktree(branch)?;
        let target = worktree.path.to_string_lossy().to_string();
        let mut args = vec!["worktree", "remove"];
        if force {
            args.push("--force");
        }
        args.push(&target);
        self.git(&args)?;
        // `feature/x` leaves an empty `.nit/feature` behind.
        let mut dir = worktree.path.parent();
        let stop = self.worktrees_dir();
        while let Some(d) = dir {
            if d == stop || !d.starts_with(&stop) || fs::remove_dir(d).is_err() {
                break;
            }
            dir = d.parent();
        }
        Ok(worktree)
    }

    fn ref_exists(&self, name: &str) -> bool {
        git_ok(self.root(), &["show-ref", "--verify", "--quiet", name])
    }

    /// What a branch forks from, and its diff is from: `given` (the
    /// worktree's, else its repo's in the config), else
    /// [`Self::default_base`].
    ///
    /// NOTE(canonical): making a worktree and diffing one both ask this,
    /// so a diff is from what the branch was forked from.
    pub fn base(&self, given: Option<&str>) -> String {
        given.map_or_else(|| self.default_base(), str::to_string)
    }

    /// The remote's default branch (`origin/main`, say) when the clone knows
    /// it, else the main checkout's branch, else `HEAD`. Never `HEAD` when
    /// there is a name: in a worktree, `HEAD` is the worktree's own.
    pub fn default_base(&self) -> String {
        let named = |args: &[&str]| self.git(args).ok().filter(|s| !s.is_empty());
        named(&["symbolic-ref", "--short", "refs/remotes/origin/HEAD"])
            .or_else(|| named(&["symbolic-ref", "--short", "HEAD"]))
            .unwrap_or_else(|| "HEAD".to_string())
    }

    /// Copy the configured untracked files from the main checkout. A path that
    /// isn't there is skipped: `.env` is optional in most repos.
    fn copy_files(&self, worktree: &Path, paths: &[String]) -> Result<(), CheckoutError> {
        for relative in paths {
            let from = self.root().join(relative);
            if !from.is_file() {
                continue;
            }
            let to = worktree.join(relative);
            let io = |error| CheckoutError::Io {
                path: to.clone(),
                error,
            };
            if let Some(parent) = to.parent() {
                fs::create_dir_all(parent).map_err(io)?;
            }
            fs::copy(&from, &to).map_err(io)?;
        }
        Ok(())
    }

    /// Run the repo's `on_create` command in the new worktree.
    fn on_create(worktree: &Path, command: &str) -> Result<(), CheckoutError> {
        let output = Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(worktree)
            .output()
            .map_err(|error| CheckoutError::Io {
                path: worktree.to_path_buf(),
                error,
            })?;
        if output.status.success() {
            return Ok(());
        }
        let mut text = String::from_utf8_lossy(&output.stdout).to_string();
        text.push_str(&String::from_utf8_lossy(&output.stderr));
        Err(CheckoutError::OnCreate {
            path: worktree.to_path_buf(),
            status: output.status.to_string(),
            output: text.trim().to_string(),
        })
    }
}
