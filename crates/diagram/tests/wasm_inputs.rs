//! The wasm fingerprint must cover every engine source, or `just wasm-check` passes on a stale `diagram.wasm`.

use std::path::Path;
use std::process::Command;

#[test]
fn fingerprint_inputs_follow_the_bridge_imports() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let output = Command::new("bash")
        .arg("scripts/wasm.sh")
        .arg("inputs")
        .current_dir(root)
        .output()?;
    assert!(output.status.success(), "wasm.sh inputs failed");
    let listed = String::from_utf8(output.stdout)?;
    let has = |name: &str| {
        listed
            .lines()
            .any(|line| line == format!("crates/diagram/src/{name}"))
    };
    // Reached only through other modules: the hand-written list missed both.
    for reached in [
        "bridge.rs",
        "lib.rs",
        "icons.rs",
        "flow.rs",
        "layout/layers.rs",
        // Compiled into the module with `include_str!`.
        "flow/interactive.js",
        "flow/interactive.css",
    ] {
        assert!(has(reached), "{reached} is missing from:\n{listed}");
    }
    // Native-only modules do not change the module's bytes.
    for native in ["main.rs", "serve.rs"] {
        assert!(!has(native), "{native} should not be listed:\n{listed}");
    }
    Ok(())
}
