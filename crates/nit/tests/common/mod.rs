//! Shared setup for the command line's tests.
//!
//! A [`Sandbox`] owns temporary config and data roots, and serves both
//! kinds of test: [`Sandbox::paths`] for building a command's context
//! in-process through the `nit_cli` library, [`Sandbox::nit`] for
//! running the binary. Nothing here touches the test process's own
//! environment, so tests run in parallel, and nothing reaches the
//! account's own daemon.

use std::path::Path;

use assert_cmd::Command;
use nit_core::paths::AppPaths;
use tempfile::TempDir;

/// The variables that would point nit somewhere other than the sandbox.
const OVERRIDES: &[&str] = &[
    "NIT_CONFIG_DIR",
    "NIT_DATA_DIR",
    "NIT_SOCKET",
    "NIT_NO_AUTOSTART",
];

/// Temporary roots for one test. Removed on drop.
pub struct Sandbox {
    config: TempDir,
    data: TempDir,
}

impl Sandbox {
    pub fn new() -> Self {
        Self {
            config: TempDir::new().unwrap(),
            data: TempDir::new().unwrap(),
        }
    }

    /// nit's paths under this sandbox: the layout the binary resolves
    /// from the roots [`Self::nit`] gives it.
    pub fn paths(&self) -> AppPaths {
        AppPaths::under(self.config.path(), self.data.path())
    }

    /// The `nit` binary, pointed at this sandbox, running in `dir`. It
    /// may not start a daemon unless a test says so.
    pub fn nit_in(&self, dir: &Path) -> Command {
        let mut cmd = Command::cargo_bin("nit").expect("the nit binary");
        for name in OVERRIDES {
            cmd.env_remove(name);
        }
        cmd.env("XDG_CONFIG_HOME", self.config.path())
            .env("XDG_DATA_HOME", self.data.path())
            .env("NIT_NO_AUTOSTART", "1")
            .current_dir(dir);
        cmd
    }

    /// The `nit` binary, pointed at this sandbox.
    pub fn nit(&self) -> Command {
        self.nit_in(self.data.path())
    }
}
