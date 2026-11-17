//! Build script: make sure the web client's `dist` directory exists.
//!
//! The Yew app is built by Trunk (`make web`) into `web/dist/`, which
//! `server::http::spa` embeds with `rust_embed`. This script does not run
//! Trunk: Trunk is a nested `cargo` invocation, and under the outer build
//! it deadlocks on cargo's lock. All it does is guarantee the folder
//! exists (`rust_embed` needs it at compile time) and say so when it is
//! empty.

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR");
    let dist = PathBuf::from(manifest_dir).join("web/dist");
    fs::create_dir_all(&dist).ok();

    let empty = fs::read_dir(&dist)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(true);
    if empty {
        println!("cargo:warning=web/dist is empty: run `make web` to build the web client");
    }
    println!("cargo:rerun-if-changed=web/dist");
}
