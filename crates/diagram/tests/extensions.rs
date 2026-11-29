//! The model file may be called `name.diagram.yaml` or, as before, any other `.yaml` name.

use std::path::Path;
use std::process::Command;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn bin(args: &[&str], model: &Path) -> std::io::Result<bool> {
    Ok(Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
        .args(args)
        .arg(model)
        .output()?
        .status
        .success())
}

#[test]
fn old_and_new_names_validate_and_render() -> TestResult {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let dir = tempfile::tempdir()?;
    let examples = dir.path().join("examples");
    std::fs::create_dir_all(&examples)?;
    for f in std::fs::read_dir(fixtures.join("examples"))? {
        let f = f?.path();
        if let Some(name) = f.file_name() {
            std::fs::copy(&f, examples.join(name))?;
        }
    }
    for name in ["m.yaml", "m.yml", "m.diagram.yaml"] {
        let model = dir.path().join(name);
        std::fs::copy(fixtures.join("model.diagram.yaml"), &model)?;
        assert!(bin(&["validate"], &model)?, "validate {name}");
        assert!(bin(&["views"], &model)?, "views {name}");
        assert!(bin(&["render"], &model)?, "render {name}");
    }
    Ok(())
}
