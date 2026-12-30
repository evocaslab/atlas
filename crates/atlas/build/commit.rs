//! The commit a build comes from, shared by `build.rs` and its test.

use std::path::Path;
use std::process::Command;

/// What `git -C root <args>` prints, trimmed; `None` when `root` is not a checkout of its own or git cannot say.
pub fn git(root: &Path, args: &[&str]) -> Option<String> {
    // Without this, a source tree unpacked inside some other repository would report that repository's commit.
    if !root.join(".git").exists() {
        return None;
    }
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?.trim().to_owned();
    (output.status.success() && !text.is_empty()).then_some(text)
}

/// `0.1.0 (1a2b3c4d5e)`, or `0.1.0` when the source has no git data.
pub fn version(package: &str, root: &Path) -> String {
    git(root, &["rev-parse", "--short=10", "HEAD"]).map_or_else(
        || package.to_owned(),
        |commit| format!("{package} ({commit})"),
    )
}
