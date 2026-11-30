//! What a command runs against.
//!
//! Two tiers, built in order:
//!
//! - [`AppCtx`]: everything resolvable before we know which command this
//!   is — where nit's files are ([`AppPaths`]) and how it was invoked
//!   ([`Flags`]). Built once, in `main`, and handed to every command's
//!   `build_context`.
//! - [`Ctx`]: this user's daemon, answering. What most commands want,
//!   since every command but a few is a call to it.
//!
//! A command that wants neither takes `()`; one that wants nit's files
//! but not a daemon (`nit daemon …`, `nit serve`) takes [`AppPaths`].

pub mod daemon;

use std::io::{self, IsTerminal};

use colored::control;
use nit_api::server::ServerInfo;
use nit_api::API_VERSION;
use nit_core::paths::AppPaths;

use crate::cli::client::{Client, ClientError};
use crate::cli::ui;

pub use daemon::StartError;

#[derive(Debug, thiserror::Error)]
pub enum ContextError {
    #[error(transparent)]
    Start(#[from] StartError),
    #[error("the nit daemon could not be asked what it serves: {0}")]
    Info(#[from] ClientError),
    #[error(
        "the nit daemon serves version {daemon} of nit's procedures, and this nit speaks \
         {cli}: restart it as this nit (`nit daemon restart`)"
    )]
    Api { daemon: u32, cli: u32 },
}

/// Flags that apply to every command, from the top-level CLI and the
/// environment it was run in.
#[derive(Debug, Clone, Copy)]
pub struct Flags {
    /// Results as JSON.
    pub json: bool,
    /// No color or symbols.
    pub plain: bool,
    /// Whether a command may start the daemon when none answers.
    pub autostart: bool,
}

impl Default for Flags {
    fn default() -> Self {
        Self {
            json: false,
            plain: false,
            autostart: true,
        }
    }
}

/// Everything resolvable before we know which command this is: where
/// nit's files are, and how it was invoked.
///
/// Built once in `main` and handed to every command's `build_context`.
#[derive(Debug, Clone)]
pub struct AppCtx {
    pub paths: AppPaths,
    pub flags: Flags,
}

impl AppCtx {
    pub fn load(paths: AppPaths, flags: Flags) -> Self {
        Self { paths, flags }
    }

    /// Process-wide state, set once.
    ///
    /// Everything here writes a global, so it happens in one place
    /// rather than scattered down `main`. Must run before any thread is
    /// spawned.
    pub fn set_globals(&self) {
        ui::set_plain(self.flags.plain);
        ui::set_json(self.flags.json);
        // `colored` decides from stdout, but status lines go to stderr.
        if !self.flags.plain && io::stderr().is_terminal() {
            control::set_override(true);
        }
    }
}

/// This user's daemon, and nit's files.
///
/// Build it with [`Ctx::connect`], which starts the daemon if none is
/// answering, or [`Ctx::as_is`] for a command that must never start one.
pub struct Ctx {
    pub paths: AppPaths,
    pub flags: Flags,
    pub client: Client,
}

impl Ctx {
    /// The daemon, started first if it isn't running.
    /// It must serve the procedures as this nit knows them.
    pub fn connect(app: AppCtx) -> Result<Self, ContextError> {
        daemon::ensure(&app.paths, app.flags.autostart)?;
        let ctx = Self::as_is(app);
        let info = ctx.client.call(&ServerInfo {})?;
        if info.api_version != API_VERSION {
            return Err(ContextError::Api {
                daemon: info.api_version,
                cli: API_VERSION,
            });
        }
        Ok(ctx)
    }

    /// The daemon, whether or not anything is answering: for `nit hook`,
    /// which never starts one.
    pub fn as_is(app: AppCtx) -> Self {
        let client = Client::new(app.paths.socket());
        Self {
            paths: app.paths,
            flags: app.flags,
            client,
        }
    }
}
