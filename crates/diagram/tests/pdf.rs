//! Tests of `pdf::print` failure paths and `evocaslab-atlas-diagram render --format pdf --chrome`.

#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use evocaslab_atlas_diagram::{RenderError, pdf};

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/model.diagram.yaml")
}

fn render_pdf(out: Option<&Path>, chrome: Option<&str>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"));
    cmd.arg("render").arg(fixture()).args(["--format", "pdf"]);
    if let Some(path) = out {
        cmd.arg("-o").arg(path);
    }
    if let Some(bin) = chrome {
        cmd.args(["--chrome", bin]);
    }
    cmd.output().unwrap()
}

#[cfg(unix)]
fn fake_chrome(dir: &Path, name: &str, body: &str) -> String {
    use std::os::unix::fs::PermissionsExt as _;

    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
    path.to_str().unwrap().to_owned()
}

#[test]
fn print_fails_when_the_temp_page_cannot_be_written() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("missing/diagram.pdf");
    let err = pdf::print("chrome-not-run", "<html></html>", &out).unwrap_err();
    let RenderError::Io(path, source) = err else {
        panic!("expected RenderError::Io, got {err:?}");
    };
    assert!(path.ends_with("diagram.print.html"), "{path}");
    assert_eq!(source.kind(), io::ErrorKind::NotFound);
}

/// `/dev/full` refuses every write but resolves and can be unlinked, so only the write step can report it.
#[cfg(target_os = "linux")]
#[test]
fn print_reports_a_failed_write_of_the_temp_page() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("diagram.pdf");
    std::os::unix::fs::symlink("/dev/full", out.with_extension("print.html")).unwrap();
    let err = pdf::print("chrome-not-run", "<html></html>", &out).unwrap_err();
    let RenderError::Io(_, source) = err else {
        panic!("expected RenderError::Io, got {err:?}");
    };
    assert_eq!(source.kind(), io::ErrorKind::StorageFull);
}

#[test]
fn print_fails_when_chrome_cannot_start_and_removes_the_temp_page() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("diagram.pdf");
    let missing = dir.path().join("no-such-chrome");
    let err = pdf::print(missing.to_str().unwrap(), "<html></html>", &out).unwrap_err();
    let RenderError::Chrome(msg) = err else {
        panic!("expected RenderError::Chrome, got {err:?}");
    };
    assert!(msg.contains("no-such-chrome"), "{msg}");
    assert!(!out.with_extension("print.html").exists());
}

#[cfg(unix)]
#[test]
fn print_fails_when_chrome_exits_non_zero_even_if_out_exists() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("diagram.pdf");
    let script = r#"set -eu
out="${4#--print-to-pdf=}"
printf '%s\n' '%PDF-1.4' > "$out"
printf '%s\n' 'chrome render failed' >&2
exit 1"#;
    let chrome = fake_chrome(dir.path(), "chrome-fail", script);
    let err = pdf::print(&chrome, "<html></html>", &out).unwrap_err();
    let RenderError::Chrome(msg) = err else {
        panic!("expected RenderError::Chrome, got {err:?}");
    };
    assert_eq!(msg, "chrome render failed");
    assert!(!out.with_extension("print.html").exists());
}

#[cfg(unix)]
#[test]
fn print_fails_when_chrome_succeeds_without_writing_the_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("diagram.pdf");
    let script = "printf '%s\\n' 'no pdf written' >&2\nexit 0";
    let chrome = fake_chrome(dir.path(), "chrome-no-output", script);
    let err = pdf::print(&chrome, "<html></html>", &out).unwrap_err();
    let RenderError::Chrome(msg) = err else {
        panic!("expected RenderError::Chrome, got {err:?}");
    };
    assert_eq!(msg, "no pdf written");
    assert!(!out.with_extension("print.html").exists());
}

#[cfg(unix)]
#[test]
fn print_fails_when_the_temp_page_cannot_be_removed() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("diagram.pdf");
    let script = r#"set -eu
out="${4#--print-to-pdf=}"
src="${5#file://}"
rm "$src"
printf '%s\n' '%PDF-1.4' > "$out""#;
    let chrome = fake_chrome(dir.path(), "chrome-removes-tmp", script);
    let err = pdf::print(&chrome, "<html></html>", &out).unwrap_err();
    let RenderError::Io(path, source) = err else {
        panic!("expected RenderError::Io, got {err:?}");
    };
    assert!(path.ends_with("diagram.print.html"), "{path}");
    assert_eq!(source.kind(), io::ErrorKind::NotFound);
}

#[test]
fn cli_pdf_export_requires_out() {
    let out = render_pdf(None, None);
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{err}");
    assert!(
        err.contains("`--out FILE.pdf` is required for pdf"),
        "{err}"
    );
}

#[test]
fn cli_pdf_export_fails_with_a_missing_chrome_binary() {
    let dir = tempfile::tempdir().unwrap();
    let pdf = dir.path().join("diagram.pdf");
    let missing = dir.path().join("no-such-chrome");
    let out = render_pdf(Some(&pdf), Some(missing.to_str().unwrap()));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(!out.status.success(), "{err}");
    assert!(err.contains("chrome:"), "{err}");
    assert!(err.contains("no-such-chrome"), "{err}");
    assert!(!pdf.with_extension("print.html").exists());
}

#[cfg(unix)]
#[test]
fn cli_pdf_export_runs_the_chrome_flag_and_propagates_failure() {
    let dir = tempfile::tempdir().unwrap();
    let ok_pdf = dir.path().join("ok.pdf");
    let ok_script = r#"set -eu
out="${4#--print-to-pdf=}"
src="${5#file://}"
[ "$1" = "--headless" ]
[ "$2" = "--no-sandbox" ]
[ "$3" = "--no-pdf-header-footer" ]
[ "$out" != "$4" ]
[ "$src" != "$5" ]
grep -q 'size:A3 landscape' "$src"
grep -q '<svg' "$src"
printf '%s\n' '%PDF-1.4' > "$out""#;
    let ok_chrome = fake_chrome(dir.path(), "chrome-ok", ok_script);
    let ok = render_pdf(Some(&ok_pdf), Some(&ok_chrome));
    let err = String::from_utf8_lossy(&ok.stderr);
    assert!(ok.status.success(), "{err}");
    assert_eq!(fs::read_to_string(&ok_pdf).unwrap(), "%PDF-1.4\n");
    assert!(!ok_pdf.with_extension("print.html").exists());

    let bad_pdf = dir.path().join("bad.pdf");
    let bad_script = "printf '%s\\n' 'cli chrome boom' >&2\nexit 1";
    let bad_chrome = fake_chrome(dir.path(), "chrome-bad", bad_script);
    let bad = render_pdf(Some(&bad_pdf), Some(&bad_chrome));
    let err = String::from_utf8_lossy(&bad.stderr);
    assert!(!bad.status.success(), "{err}");
    assert!(err.contains("cli chrome boom"), "{err}");
    assert!(!bad_pdf.with_extension("print.html").exists());
}
