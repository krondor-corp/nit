//! The `Op` trait and the `command_enum!` macro. Every subcommand is a
//! struct that implements `Op`; the macro stitches the variants into one
//! dispatchable enum with unified output and error types.

use std::fmt::{self, Display};

use serde::Serialize;

use crate::cli::ctx::Ctx;
use crate::cli::ui;

pub trait Op {
    type Output: Display;
    type Error: std::error::Error + Send + Sync + 'static;

    fn run(&self, ctx: &Ctx) -> Result<Self::Output, Self::Error>;
}

/// An `Op` that prints nothing to stdout (it only reported progress, on
/// stderr). Displays as the empty string.
pub struct NoOutput;

impl Display for NoOutput {
    fn fmt(&self, _f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Ok(())
    }
}

/// A result with two renderings: JSON under `--json`, else the text its
/// [`Render`] impl gives.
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

macro_rules! command_enum {
    (
        $(#[$meta:meta])*
        pub enum $name:ident {
            $(
                $(#[$vmeta:meta])*
                $variant:ident($type:ty)
            ),* $(,)?
        }
    ) => {
        $(#[$meta])*
        pub enum $name {
            $(
                $(#[$vmeta])*
                $variant($type)
            ),*
        }

        // One of these is made per run of the program: the size of its
        // largest result is not worth a box at every command.
        #[allow(clippy::large_enum_variant)]
        // One of these is made per run of the program: the size of its
        // largest result is not worth a box at every command.
        #[allow(clippy::large_enum_variant)]
        pub enum OpOutput {
            $($variant(<$type as $crate::cli::op::Op>::Output)),*
        }

        pub enum OpError {
            $($variant(<$type as $crate::cli::op::Op>::Error)),*
        }

        impl std::fmt::Display for OpOutput {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                match self {
                    $(OpOutput::$variant(o) => o.fmt(f)),*
                }
            }
        }

        impl std::fmt::Display for OpError {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                match self {
                    $(OpError::$variant(e) => e.fmt(f)),*
                }
            }
        }

        impl std::fmt::Debug for OpError {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                match self {
                    $(OpError::$variant(e) => std::fmt::Debug::fmt(e, f)),*
                }
            }
        }

        impl std::error::Error for OpError {
            fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
                match self {
                    $(OpError::$variant(e) => e.source()),*
                }
            }
        }

        impl $crate::cli::op::Op for $name {
            type Output = OpOutput;
            type Error = OpError;

            fn run(&self, ctx: &$crate::cli::ctx::Ctx) -> Result<OpOutput, OpError> {
                match self {
                    $($name::$variant(cmd) => cmd
                        .run(ctx)
                        .map(OpOutput::$variant)
                        .map_err(OpError::$variant)),*
                }
            }
        }
    };
}

pub(crate) use command_enum;
