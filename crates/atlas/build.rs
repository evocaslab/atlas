//! Puts the version with its commit into `ATLAS_VERSION`, which `--version` prints.

#[path = "build/commit.rs"]
mod commit;

use std::path::Path;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    println!(
        "cargo:rustc-env=ATLAS_VERSION={}",
        commit::version(env!("CARGO_PKG_VERSION"), &root)
    );
    println!("cargo:rerun-if-changed=build");
    // The reflog grows on every commit and checkout; HEAD alone does not change on a commit.
    for name in ["HEAD", "logs/HEAD"] {
        if let Some(path) = commit::git(&root, &["rev-parse", "--git-path", name]) {
            let path = root.join(path);
            if path.exists() {
                println!("cargo:rerun-if-changed={}", path.display());
            }
        }
    }
}
