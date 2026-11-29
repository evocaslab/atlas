//! Landscape A3 PDF through headless Chrome (pilot; a Rust-native PDF is a later option).

use std::path::Path;
use std::process::Command;

use crate::RenderError;

/// Print `html` (a print page) to `out` with the given Chrome binary.
///
/// # Errors
///
/// Returns an error when the temporary page cannot be written, Chrome cannot start, or it exits with a failure.
pub fn print(chrome: &str, html: &str, out: &Path) -> Result<(), RenderError> {
    let tmp = out.with_extension("print.html");
    std::fs::write(&tmp, html).map_err(|e| RenderError::Io(tmp.display().to_string(), e))?;
    let abs =
        std::fs::canonicalize(&tmp).map_err(|e| RenderError::Io(tmp.display().to_string(), e))?;
    // bulwark:ignore rust-command-dynamic chrome is the user's own --chrome flag, run as the user, no shell
    let status = Command::new(chrome)
        .args(["--headless", "--no-sandbox", "--no-pdf-header-footer"])
        .arg(format!("--print-to-pdf={}", out.display()))
        .arg(format!("file://{}", abs.display()))
        .output()
        .map_err(|e| RenderError::Chrome(format!("{chrome}: {e}")));
    std::fs::remove_file(&tmp).map_err(|e| RenderError::Io(tmp.display().to_string(), e))?;
    let output = status?;
    if output.status.success() && out.exists() {
        Ok(())
    } else {
        Err(RenderError::Chrome(
            String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        ))
    }
}
