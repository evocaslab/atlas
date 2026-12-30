//! The worked example of `skills/atlas/SKILL.md` ("No model yet") must stay valid and renderable.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use std::path::PathBuf;
use std::process::{Command, Output};

fn example_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/examples/from-description")
}

fn atlas(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn from_description_example_validates_strictly() {
    let dir = example_dir();
    let out = atlas(&["validate", dir.to_str().unwrap(), "--strict"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{stdout}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("5 elements, 3 relations, 1 views"),
        "{stdout}"
    );
}

#[test]
fn from_description_example_renders_its_view() {
    let dir = example_dir();
    let out = atlas(&[
        "render",
        "overview",
        dir.to_str().unwrap(),
        "--format",
        "svg",
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("<svg"));
}
