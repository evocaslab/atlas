//! `--version` names the commit of the build.

#[path = "../build/commit.rs"]
mod commit;

use std::path::Path;
use std::process::Command;

#[test]
fn version_prints_the_short_commit_of_the_checkout() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let expected = commit::version(env!("CARGO_PKG_VERSION"), &root);
    let output = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas"))
        .arg("--version")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        format!("evocaslab-atlas {expected}\n")
    );
}

#[test]
fn a_source_tree_without_git_data_prints_the_package_version() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(commit::version("0.1.0", dir.path()), "0.1.0");
}
