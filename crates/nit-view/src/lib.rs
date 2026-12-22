//! What every client works out from what the daemon says, to show it: the
//! CLI, the TUI and the web app (which is wasm, so nothing here reads a
//! clock, a file or a socket). How it is drawn is each client's own.

mod step;
mod timeline;

pub use step::{Mark, Shown};
pub use timeline::{Entry, Item, Timeline, Turn};
