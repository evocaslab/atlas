//! One test per layout, page and command-line defect (B-270101-desk-bugs-diagram-render-and-cli).
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::fmt::Write as _;
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Command, Stdio};

use evocaslab_atlas_diagram::behavior::{self, Behavior};
use evocaslab_atlas_diagram::html::{self, Documents};
use evocaslab_atlas_diagram::layout::{self, Density, Orientation};
use evocaslab_atlas_diagram::model::Model;
use evocaslab_atlas_diagram::svg;

/// One box with one source, in a container inside another.
const NESTED: &str = r##"
title: "T"
groups:
  - {id: p, label: "P"}
  - {id: c, label: "C", parent: p}
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: d, kind: document, role: collector, label: "D", sources: [a], group: c}
  - {id: o, kind: program, role: output, label: "O"}
edges:
  - {from: d, to: o, label: "x"}
"##;

fn bin() -> Command {
    Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"))
}

/// `diff` of `yaml` with itself, with `args` added; the exit code.
fn diff_same(yaml: &str, args: &[&str]) -> Option<i32> {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("m.yaml");
    fs::write(&model, yaml).unwrap();
    bin()
        .arg("diff")
        .args([&model, &model])
        .args(args)
        .status()
        .unwrap()
        .code()
}

#[test]
fn diff_hide_of_a_source_does_not_fail_validation() {
    // Two sources: with the only one hidden the source rule would not apply at all.
    let two = NESTED.replace(
        "edges:",
        "  - {id: b, kind: source, label: \"B\", color: \"#0072B2\"}\n  - {id: e, kind: document, role: collector, label: \"E\", sources: [b]}\nedges:",
    );
    assert_eq!(diff_same(&two, &["--hide", "a"]), Some(0));
}

#[test]
fn diff_fold_takes_a_container_and_the_one_inside_it() {
    assert_eq!(diff_same(NESTED, &["--fold", "p,c"]), Some(0));
}

#[test]
fn serve_of_a_bare_file_name_sees_a_new_neighbour_file() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("model.yaml"), NESTED).unwrap();
    let mut child = bin()
        .args(["serve", "model.yaml"])
        .current_dir(dir.path())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    let rest = line.trim().strip_prefix("http://127.0.0.1:").unwrap();
    let (port, token) = rest.split_once("/?t=").unwrap();
    let version = || {
        let mut c = TcpStream::connect(format!("127.0.0.1:{port}")).unwrap();
        write!(
            c,
            "GET /version?t={token} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n\r\n"
        )
        .unwrap();
        let mut reply = String::new();
        c.read_to_string(&mut reply).unwrap();
        reply.split_once("\r\n\r\n").unwrap().1.to_owned()
    };
    let before = version();
    fs::write(dir.path().join("note.md"), "new").unwrap();
    let after = version();
    child.kill().unwrap_or_default();
    child.wait().unwrap_or_default();
    assert_ne!(before, after);
}

#[test]
fn share_prints_the_address_it_is_bound_to() {
    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("model.yaml");
    fs::write(&model, NESTED).unwrap();
    let mut child = bin()
        .arg("share")
        .arg(&model)
        .args(["--bind", "::1"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap())
        .read_line(&mut line)
        .unwrap();
    child.kill().unwrap_or_default();
    child.wait().unwrap_or_default();
    assert!(line.starts_with("http://[::1]:"), "{line}");
}

#[cfg(unix)]
#[test]
fn a_pdf_render_removes_the_edits_backup() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let model = dir.path().join("model.yaml");
    fs::write(&model, NESTED).unwrap();
    let backup = dir.path().join("model.edits.json.bak");
    fs::write(&backup, "{}").unwrap();
    let chrome = dir.path().join("chrome");
    fs::write(
        &chrome,
        "#!/bin/sh\nfor a; do case $a in --print-to-pdf=*) : > \"${a#--print-to-pdf=}\";; esac; done\n",
    )
    .unwrap();
    fs::set_permissions(&chrome, fs::Permissions::from_mode(0o755)).unwrap();
    let status = bin()
        .arg("render")
        .arg(&model)
        .args(["--format", "pdf", "-o"])
        .arg(dir.path().join("out.pdf"))
        .arg("--chrome")
        .arg(&chrome)
        .status()
        .unwrap();
    assert!(status.success());
    assert!(!backup.exists());
}

/// The number after `key="` in `text`.
fn attr(text: &str, key: &str) -> i32 {
    let (_, rest) = text.split_once(&format!("{key}=\"")).unwrap();
    rest.split_once('"').unwrap().0.parse().unwrap()
}

#[test]
fn a_left_to_right_self_loop_keeps_its_label_by_the_loop() {
    let chart = Behavior::parse(concat!(
        "kind: flowchart\ntitle: T\ndirection: LR\n",
        "nodes:\n  - {id: a, label: Busy}\n",
        "edges:\n  - {from: a, to: a, label: wait for the next one}\n",
    ))
    .unwrap();
    let svg = behavior::render_svg(&chart).unwrap();
    // The head marker's path comes first; the loop is the path that has the arrow head.
    let path = svg
        .split("<path d=\"")
        .find(|p| p.contains("marker-end"))
        .unwrap();
    let lowest = path
        .split_once('"')
        .unwrap()
        .0
        .split(['M', 'L'])
        .filter_map(|p| p.trim().split_once(',')?.1.parse::<i32>().ok())
        .max()
        .unwrap();
    let (before, _) = svg.split_once(">wait for the next one<").unwrap();
    let text = before.rsplit_once("<text").unwrap().1;
    let gap = attr(text, "y") - lowest;
    assert!((0..40).contains(&gap), "label {gap} below the loop");
}

/// Enough collectors to split into two columns, so a line to a consumer skips two columns of unlike heights.
#[test]
fn a_line_skipping_two_columns_crosses_no_box() {
    let mut text = String::from("title: T\nnodes:\n");
    for i in 0..12 {
        writeln!(
            text,
            "  - {{id: c{i}, kind: document, role: collector, label: C{i}, unknown: true}}"
        )
        .unwrap();
    }
    for i in 0..6 {
        writeln!(
            text,
            "  - {{id: o{i}, kind: program, role: output, label: \"a much longer result name that wraps over several lines number {i}\"}}"
        )
        .unwrap();
        writeln!(
            text,
            "  - {{id: k{i}, kind: program, role: consumer, label: K{i}}}"
        )
        .unwrap();
    }
    text.push_str("edges:\n");
    for i in 0..6 {
        writeln!(text, "  - {{from: c{i}, to: k{}}}", 5 - i).unwrap();
    }
    let model = Model::parse(&text).unwrap();
    let placed = layout::layout(&model, "full").unwrap();
    for e in &placed.edges {
        for w in e.points.windows(2).filter(|w| w[0].1 == w[1].1) {
            let (y, lo, hi) = (w[0].1, w[0].0.min(w[1].0), w[0].0.max(w[1].0));
            for n in &placed.nodes {
                let r = n.rect;
                let over = n.id != e.from && n.id != e.to && r.y < y && y < r.y + r.h;
                assert!(
                    !(over && lo < r.x + r.w && r.x < hi),
                    "{}->{} runs over {}",
                    e.from,
                    e.to,
                    n.id
                );
            }
        }
    }
}

#[test]
fn bands_without_sources_keep_each_heading_on_its_band() {
    let model = Model::parse(concat!(
        "title: T\ndefault_when: false\nnodes:\n",
        "  - {id: t, kind: datum, role: collector, label: Tbl}\n",
        "  - {id: o, kind: program, role: output, label: O}\n",
        "edges:\n  - {from: t, to: o}\n",
    ))
    .unwrap();
    let l = layout::layout_in(&model, "full", Density::Normal, Orientation::Bands).unwrap();
    assert_eq!(l.col_heads, ["Вхідні дані", "Результати"]);
    assert_eq!(l.col_y.len(), 2);
}

/// The page as the library builds it without the wasm module.
fn page() -> String {
    let m = Model::parse(NESTED).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    html::page(&m, &l, &svg::render(&l), Documents::All)
}

#[test]
fn editing_the_name_redraws_the_title_not_the_close_button() {
    let p = page();
    assert!(!p.contains("P.firstChild.textContent"));
    assert!(p.contains("P.querySelector(\".ptitle\").replaceWith"));
}

#[test]
fn a_page_without_wasm_never_reads_the_model_constant_unguarded() {
    let p = page();
    assert!(!p.contains("const MODEL="), "no module, no constant");
    assert!(p.contains("typeof MODEL===\"undefined\")return"));
    assert!(p.contains("const entry=id=>typeof MODEL===\"undefined\"?undefined:"));
}

/// A serve that is already on the https port belongs to someone else: share must neither replace it nor, on
/// exit, switch it off.
#[cfg(unix)]
#[test]
fn share_refuses_an_https_port_already_served_and_leaves_it_on() {
    use std::os::unix::fs::PermissionsExt as _;

    let dir = tempfile::tempdir().unwrap();
    let calls = dir.path().join("calls");
    let fake = dir.path().join("tailscale");
    std::fs::write(
        &fake,
        format!(
            // Anything but `status` fails, so that a missing check ends the run instead of serving for ever.
            "#!/bin/sh\necho \"$*\" >> '{}'\n[ \"$2\" = status ] || exit 1\necho '{{\"Web\":{{\"host.example.ts.net:8443\":{{}}}}}}'\n",
            calls.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths(
        std::iter::once(dir.path().to_path_buf()).chain(std::env::split_paths(&path)),
    )
    .unwrap();

    let out = bin()
        .env("PATH", path)
        .args(["share", "--tailscale", "--port", "0"])
        .arg(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures/model.diagram.yaml"),
        )
        .output()
        .unwrap();

    assert!(!out.status.success());
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("already uses https port 8443"), "{err}");
    assert_eq!(
        std::fs::read_to_string(&calls).unwrap(),
        "serve status --json\n"
    );
}
