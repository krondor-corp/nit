//! Makes sure the web app's built files are there to embed.
//!
//! Trunk builds the app (`crates/nit-web`, `make web`) into
//! `crates/nit-web/dist`, which `server::http::app` embeds. Trunk is not
//! run here: it is a nested cargo, and would wait on this build's lock.
//! The folder only has to exist; empty, the daemon says the app is not
//! built into it.

use std::fs;
use std::path::Path;

fn main() {
    let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nit-web/dist");
    fs::create_dir_all(&dist).expect("make crates/nit-web/dist");
    let empty = fs::read_dir(&dist).map_or(true, |mut entries| entries.next().is_none());
    if empty {
        println!("cargo:warning=crates/nit-web/dist is empty: `make web` builds the web app");
    }
    println!("cargo:rerun-if-changed=../nit-web/dist");
}
