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
/// 910,000: lowered on 2026-12-26. The module is built with wasm-opt again (883,324 bytes), so the old number left room
/// for 40 % more. A build without wasm-opt no longer fits: install binaryen, then run `just wasm-build`.
/// 995,000: a second by-group layout (`orientation: by-group`, a grid router) joins the engine: 966,810 bytes.
const WASM_CEILING: usize = 995_000;
/// The page without model data: CSS, JS, the wasm in base64 (a third larger) and the toolbar. Measured on the pilot
/// fixture, which adds only its own small model.
/// 1,750,000: the wasm of 1,155,115 bytes in base64 (see `WASM_CEILING`); the page measures 1,724,087.
/// 1,835,000: the wasm of 1,198,570 bytes; the page measures 1,782,027.
/// 1,415,000: lowered with the wasm of 883,324 bytes; the page is about 1,370,700 (the golden page plus the base64).
/// 1,525,000: the wasm of 966,810 bytes; the page is about 1,483,000.
const PAGE_CEILING: usize = 1_525_000;

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/model.diagram.yaml")
}

fn render_page(dir: &Path) -> (PathBuf, String) {
    render_page_of("model.diagram.yaml", dir)
}

fn render_page_of(name: &str, dir: &Path) -> (PathBuf, String) {
    let out = dir.join("page.html");
    let status = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
        .args(["render"])
        .arg(fixture().with_file_name(name))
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

/// The page hands `VIEW` back to the wasm engine, which looks a view up by id, not by its label.
#[test]
fn a_named_view_page_asks_the_wasm_engine_for_the_view_id() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("page.html");
    let status = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
        .args(["render"])
        .arg(fixture())
        .args(["--view", "management", "--format", "html", "-o"])
        .arg(&out)
        .status()
        .unwrap();
    assert!(status.success());
    let page = std::fs::read_to_string(&out).unwrap();
    assert!(page.contains("const VIEW=\"management\";"));
    assert!(
        page.contains("View: Management."),
        "readers still see the label"
    );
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
fn attachment_link_inputs_have_accessible_names() {
    let dir = tempfile::tempdir().unwrap();
    let (_, page) = render_page(dir.path());
    assert!(page.contains(r#"n.setAttribute("aria-label","Link name")"#));
    assert!(page.contains(r#"u.setAttribute("aria-label","Link URL")"#));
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

/// Headless Chrome's (virtual time budget, timeout) per attempt, in ms. A saturated machine can dump the DOM before the
/// wasm activates, so the second attempt waits much longer.
const BUDGETS: [(u32, u32); 2] = [(5_000, 20_000), (30_000, 90_000)];

/// The serialised DOM and the console lines of one Chrome run.
type Loaded = (String, Vec<String>);

fn is_active(dom: &str) -> bool {
    dom.contains("<body class=\"wasm\"")
}

fn load_average() -> String {
    std::fs::read_to_string("/proc/loadavg").map_or_else(
        |_| "unknown".to_owned(),
        |s| s.split_whitespace().take(3).collect::<Vec<_>>().join(" "),
    )
}

/// Run `load` with each budget until the page is active; return the last run either way.
#[expect(clippy::print_stdout, reason = "says why a page was loaded again")]
fn load_until_active(mut load: impl FnMut(usize) -> Loaded) -> Loaded {
    let mut loaded = load(0);
    for attempt in 1..BUDGETS.len() {
        if is_active(&loaded.0) {
            break;
        }
        println!(
            "wasm did not activate, loading again (load average {})",
            load_average()
        );
        loaded = load(attempt);
    }
    loaded
}

/// Load `url` in headless Chrome, again with a longer budget when the page did not activate.
fn dump_dom(chrome: &str, url: &str, dir: &Path) -> Loaded {
    load_until_active(|attempt| run_chrome(chrome, url, dir, attempt))
}

fn run_chrome(chrome: &str, url: &str, dir: &Path, attempt: usize) -> Loaded {
    let (virtual_time, timeout) = BUDGETS[attempt];
    // A fresh profile per attempt: the first Chrome may still hold its lock.
    let profile = dir.join(format!("profile-{attempt}"));
    let out = Command::new(chrome)
        .args([
            "--headless",
            "--disable-gpu",
            "--dump-dom",
            "--enable-logging=stderr",
            "--v=0",
        ])
        .arg(format!("--virtual-time-budget={virtual_time}"))
        .arg(format!("--timeout={timeout}"))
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
        is_active(dom),
        "wasm did not activate in {} attempts (load average {})",
        BUDGETS.len(),
        load_average()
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
    let (dom, console) = dump_dom(chrome, &format!("file://{}", page.display()), dir.path());
    assert_active(&dom, &console);
}

/// The page turns the engine on only when the wasm build draws the command line's SVG byte for byte, so this pins that
/// for a model with `color: auto`.
#[test]
fn a_page_with_auto_colours_draws_the_same_bytes_in_wasm() {
    let found = chrome();
    // On CI (which sets `CI`) this must run, not skip: nothing else executes the wasm on such a model.
    assert!(
        found.is_some() || std::env::var_os("CI").is_none(),
        "google-chrome is missing on CI"
    );
    let Some(chrome) = found else { return };
    let dir = tempfile::tempdir().unwrap();
    let (page, _) = render_page_of("auto-colour.diagram.yaml", dir.path());
    let (dom, console) = dump_dom(chrome, &format!("file://{}", page.display()), dir.path());
    assert_active(&dom, &console);
}

#[test]
fn a_page_that_did_not_activate_is_loaded_again() {
    let mut attempts = Vec::new();
    let (dom, _) = load_until_active(|attempt| {
        attempts.push(attempt);
        let class = if attempt == 0 { "" } else { "wasm" };
        (format!("<body class=\"{class}\">"), Vec::new())
    });
    assert_eq!(attempts, [0, 1]);
    assert!(is_active(&dom));
}

#[test]
fn an_active_page_is_loaded_once() {
    let mut attempts = 0;
    load_until_active(|_| {
        attempts += 1;
        ("<body class=\"wasm\">".to_owned(), Vec::new())
    });
    assert_eq!(attempts, 1);
}

#[test]
#[should_panic(expected = "load average")]
fn a_page_that_never_activates_fails_and_names_the_load() {
    let (dom, console) = load_until_active(|_| ("<body>".to_owned(), Vec::new()));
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
    let (dom, console) = dump_dom(chrome, line.trim(), dir.path());
    assert_active(&dom, &console);
    // the poll for file changes (`fetch('/version')`, connect-src 'self') must not be blocked
    assert!(
        !console
            .iter()
            .any(|l| l.contains("Content Security Policy"))
    );
}
