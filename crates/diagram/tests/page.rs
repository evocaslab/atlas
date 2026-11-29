//! The one-file page as a user's browser gets it: the CSP, the size budget and a headless Chrome run of the committed
//! wasm asset. The Chrome tests print why and pass when `google-chrome` is absent.
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

const WASM: &[u8] = include_bytes!("../assets/diagram.wasm");

/// The module may grow a little (about 3 %) before a test fails; raise the number in the same commit as the reason.
/// 1,115,000: the flow fold request (serde on the flow chart) added about 180 KB, unoptimised (no wasm-opt here).
/// 1,150,000: the embedded interactive style and script, the data hooks and the branch-label placement (+25 KB).
/// 1,160,000: the module rebuilt with the pinned toolchain (1.100) and no wasm-opt: 1,155,115 bytes. The earlier asset
/// used compact imports, which Chrome without `--wasm-compact-imports` rejects ("Invalid import kind 126").
/// 1,200,000: rebuilt again after the Atlas shared path-highlight and box-label changes (71cfaed71, 36d446a05): 1,167,130
/// bytes. That commit had committed a wasm-opt build from another machine (957,336 bytes, compact imports again).
/// 1,235,000: a third time (6b62244b9, e1485e10c); rebuilt without wasm-opt: 1,198,570 bytes. `wasm.sh` no longer
/// passes `--all-features`, which is what let wasm-opt emit compact imports.
const WASM_CEILING: usize = 1_235_000;
/// The page without model data: CSS, JS, the wasm in base64 (a third larger) and the toolbar. Measured on the pilot
/// fixture, which adds only its own small model.
/// 1,750,000: the wasm of 1,155,115 bytes in base64 (see `WASM_CEILING`); the page measures 1,724,087.
/// 1,835,000: the wasm of 1,198,570 bytes; the page measures 1,782,027.
const PAGE_CEILING: usize = 1_835_000;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/model.diagram.yaml")
}

fn render_page(dir: &Path) -> (PathBuf, String) {
    let out = dir.join("page.html");
    let status = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
        .args(["render"])
        .arg(fixture())
        .args(["--format", "html", "-o"])
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    let text = std::fs::read_to_string(&out).unwrap();
    (out, text)
}

#[test]
fn csp_meta_is_the_first_element_of_the_head() {
    let dir = tempfile::tempdir().unwrap();
    let (_, page) = render_page(dir.path());
    let head = page.split_once("<head>").unwrap().1;
    assert!(
        head.starts_with("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'unsafe-inline'; img-src data: blob:; connect-src 'self'"),
        "{}",
        head.chars().take(200).collect::<String>()
    );
    assert!(head.contains(evocaslab_atlas_diagram::html::CSP));
}

#[test]
fn page_and_wasm_stay_within_the_size_budget() {
    let dir = tempfile::tempdir().unwrap();
    let (_, page) = render_page(dir.path());
    assert!(
        WASM.len() <= WASM_CEILING,
        "wasm {} bytes (ceiling {WASM_CEILING})",
        WASM.len()
    );
    assert!(
        page.len() <= PAGE_CEILING,
        "page {} bytes (ceiling {PAGE_CEILING})",
        page.len()
    );
}

#[test]
fn the_page_decodes_with_from_base64_and_keeps_atob_as_the_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let (_, page) = render_page(dir.path());
    assert!(
        page.contains(
            "Uint8Array.fromBase64?Uint8Array.fromBase64(WASM):Uint8Array.from(atob(WASM)"
        )
    );
}

#[test]
fn the_page_makes_the_svg_root_a_graphics_document() {
    // The page sets the role at run time (the static SVG still says `img` until the wasm asset is rebuilt with it).
    let dir = tempfile::tempdir().unwrap();
    let (_, page) = render_page(dir.path());
    assert!(page.contains("V.setAttribute(\"role\",\"graphics-document document\")"));
}

#[test]
fn forced_colors_rules_do_not_need_the_contrast_toggle() {
    let dir = tempfile::tempdir().unwrap();
    let (_, page) = render_page(dir.path());
    assert!(page.contains("@media (forced-colors:active){#d svg"));
    assert!(page.contains("stroke:Highlight"));
}

#[expect(clippy::print_stdout, reason = "says why a Chrome test was skipped")]
fn chrome() -> Option<&'static str> {
    let ok = Command::new("google-chrome")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        println!("skipped: google-chrome is not installed");
    }
    ok.then_some("google-chrome")
}

/// Load `url` in headless Chrome; return the serialised DOM and the console lines from stderr.
fn dump_dom(chrome: &str, url: &str, profile: &Path) -> (String, Vec<String>) {
    let out = Command::new(chrome)
        .args([
            "--headless",
            "--disable-gpu",
            "--dump-dom",
            "--virtual-time-budget=5000",
            "--timeout=20000",
            "--enable-logging=stderr",
            "--v=0",
        ])
        .arg(format!("--user-data-dir={}", profile.display()))
        .arg(url)
        .output()
        .unwrap();
    let console = String::from_utf8_lossy(&out.stderr)
        .lines()
        .filter(|l| l.contains("INFO:CONSOLE"))
        .map(ToOwned::to_owned)
        .collect();
    (String::from_utf8_lossy(&out.stdout).into_owned(), console)
}

/// The number of `g.node` boxes that are tab stops in a serialised DOM.
fn node_tab_stops(dom: &str) -> (usize, usize) {
    let tags: Vec<&str> = dom
        .split("<g ")
        .skip(1)
        .filter_map(|c| c.split('>').next())
        .filter(|t| t.contains("class=\"node"))
        .collect();
    let zero = tags.iter().filter(|t| t.contains("tabindex=\"0\"")).count();
    (tags.len(), zero)
}

fn assert_active(dom: &str, console: &[String]) {
    assert!(
        dom.contains("<body class=\"wasm\""),
        "wasm did not activate"
    );
    assert!(dom.contains("role=\"graphics-document document\""));
    assert!(console.is_empty(), "console lines: {console:?}");
    let (nodes, stops) = node_tab_stops(dom);
    assert!(nodes > 1, "no boxes found");
    assert_eq!(
        stops, 1,
        "roving tabindex: one tab stop among {nodes} boxes"
    );
}

#[test]
fn file_page_runs_the_committed_wasm_without_console_output() {
    let Some(chrome) = chrome() else { return };
    let dir = tempfile::tempdir().unwrap();
    let (page, _) = render_page(dir.path());
    let (dom, console) = dump_dom(
        chrome,
        &format!("file://{}", page.display()),
        &dir.path().join("profile"),
    );
    assert_active(&dom, &console);
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        self.0.kill().unwrap_or_default();
        self.0.wait().unwrap_or_default();
    }
}

#[test]
fn served_page_runs_the_wasm_under_the_csp() {
    let Some(chrome) = chrome() else { return };
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("model.yaml");
    std::fs::copy(fixture(), &model).unwrap();
    let examples = dir.path().join("examples");
    std::fs::create_dir_all(&examples).unwrap();
    for f in
        std::fs::read_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/examples"))
            .unwrap()
    {
        let f = f.unwrap();
        std::fs::copy(f.path(), examples.join(f.file_name())).unwrap();
    }
    let mut child = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
        .arg("serve")
        .arg(&model)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let _server = Server(child);
    let (dom, console) = dump_dom(chrome, line.trim(), &dir.path().join("profile"));
    assert_active(&dom, &console);
    // the poll for file changes (`fetch('/version')`, connect-src 'self') must not be blocked
    assert!(
        !console
            .iter()
            .any(|l| l.contains("Content Security Policy"))
    );
}
