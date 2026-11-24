//! The `Op` trait: the typed shape of every command.
//!
//! A command declares what it runs against (`Context`), builds that from
//! what `main` resolved before it knew which command this was
//! (`build_context`), then does its work (`run`). How a result reads is
//! the output type's `Display`.

use std::error::Error;
use std::fmt::{self, Display};

use serde::Serialize;

use crate::cli::ui;
use crate::context::AppCtx;

/// Where a command's tracing output goes. Decided per invocation by
/// [`Op::log_sink`], before the command runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogSink {
    /// `warn` and above to stderr: one-off commands, where a warning
    /// should be seen by the person who ran it. The default.
    Stderr,
    /// `info` and above to stderr: the daemon. In the foreground that is
    /// the terminal; started in the background, whoever started it has
    /// pointed its stderr at the daemon's log, so a panic lands in the
    /// same file as everything else.
    Daemon,
}

/// A CLI operation.
pub trait Op {
    type Context;
    type Error: Error + Send + Sync + 'static;
    type Output: Display;

    /// Build this command's context from what `main` resolved before it
    /// knew which command this was.
    fn build_context(&self, app: AppCtx) -> Result<Self::Context, Self::Error>;
    fn run(&self, ctx: Self::Context) -> Result<Self::Output, Self::Error>;

    /// Where this invocation's tracing output goes. Override only when
    /// the default would be wrong: see [`LogSink::Daemon`].
    fn log_sink(&self) -> LogSink {
        LogSink::Stderr
    }
}

/// The output of a command that only reports progress, on stderr.
#[derive(Debug, Default)]
pub struct NoOutput;

impl Display for NoOutput {
    fn fmt(&self, _f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Ok(())
    }
}

/// A result with two renderings: JSON under `--json`, else the text its
/// [`Render`] impl gives.
#[derive(Debug)]
pub struct Output<T>(pub T);

/// How a result reads to a person.
pub trait Render: Serialize {
    fn render(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result;
}

impl<T: Render> Display for Output<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if ui::is_json() {
            match serde_json::to_string_pretty(&self.0) {
                Ok(s) => f.write_str(&s),
                Err(e) => write!(f, "<serialize error: {e}>"),
            }
        } else {
            self.0.render(f)
        }
    }
}

/// Generate a module's `Command` enum, with the `Op` that dispatches to
/// whichever variant was parsed.
///
/// The generated `Command` runs against [`AppCtx`]; each variant's own
/// `build_context` runs inside the generated `run`, so every command
/// turns the same `AppCtx` into the context it asked for.
#[macro_export]
macro_rules! command_enum {
    ($($(#[$attr:meta])* ($variant:ident, $type:ty)),* $(,)?) => {
        #[derive(clap::Subcommand, Debug, Clone)]
        pub enum Command {
            $(
                $(#[$attr])*
                $variant($type),
            )*
        }

        // One of these is made per run of the program: the size of its
        // largest result is not worth a box at every command.
        #[derive(Debug)]
        #[allow(clippy::large_enum_variant)]
        pub enum OpOutput {
            $($variant(<$type as $crate::cli::op::Op>::Output),)*
        }

        #[derive(Debug, thiserror::Error)]
        pub enum OpError {
            $(
                #[error(transparent)]
                $variant(<$type as $crate::cli::op::Op>::Error),
            )*
        }

        impl $crate::cli::op::Op for Command {
            type Context = $crate::context::AppCtx;
            type Error = OpError;
            type Output = OpOutput;

            fn build_context(
                &self,
                app: $crate::context::AppCtx,
            ) -> Result<$crate::context::AppCtx, Self::Error> {
                Ok(app)
            }

            fn run(&self, app: $crate::context::AppCtx) -> Result<Self::Output, Self::Error> {
                match self {
                    $(
                        Command::$variant(op) => {
                            let ctx = op.build_context(app).map_err(OpError::$variant)?;
                            op.run(ctx)
                                .map(OpOutput::$variant)
                                .map_err(OpError::$variant)
                        },
                    )*
                }
            }

            fn log_sink(&self) -> $crate::cli::op::LogSink {
                match self {
                    $(Command::$variant(op) => op.log_sink(),)*
                }
            }
        }

        impl std::fmt::Display for OpOutput {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                match self {
                    $(
                        OpOutput::$variant(output) => write!(f, "{}", output),
                    )*
                }
            }
        }
    };
}
