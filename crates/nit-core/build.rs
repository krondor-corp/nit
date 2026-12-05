//! Says which build this is: the commit it was built from, and whether
//! the tree had changes then. `nit_core::VERSION` carries it, so a
//! daemon and a CLI built from different sources can be told apart
//! though both are "0.1.0".

use std::path::Path;
use std::process::Command;

fn main() {
    let git = |args: &[&str]| {
        let output = Command::new("git").args(args).output().ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_string())
    };
    let commit = git(&["rev-parse", "--short=9", "HEAD"]);
    let dirty = git(&["status", "--porcelain"]).is_some_and(|changed| !changed.is_empty());
    let build = match (commit, dirty) {
        (Some(commit), true) => format!("{commit}+"),
        (Some(commit), false) => commit,
        // Built from an archive, with no repository: there is none to name.
        (None, _) => "unknown".to_string(),
    };
    println!("cargo:rustc-env=NIT_BUILD={build}");
    // Built again when the commit, or what is staged, changes.
    if let Some(dir) = git(&["rev-parse", "--absolute-git-dir"]) {
        for file in ["HEAD", "index"] {
            println!(
                "cargo:rerun-if-changed={}",
                Path::new(&dir).join(file).display()
            );
        }
    }
    println!("cargo:rerun-if-changed=build.rs");
}
