//! The diff between two models: the change list, the marks in the picture, the text format and the exit code.

use std::path::Path;
use std::process::Command;

use evocaslab_atlas_diagram::diff::{self, Change};
use evocaslab_atlas_diagram::layout::{Mark, Orientation};
use evocaslab_atlas_diagram::model::Model;
use evocaslab_atlas_diagram::{render_svg, svg};

const BASE: &str = include_str!("fixtures/model.diagram.yaml");

#[expect(clippy::unwrap_used, reason = "test helper")]
fn parse(text: &str) -> Model {
    Model::parse(text).unwrap()
}

/// The fixture with a few edits: a box gone, a box new, a label and a line label changed, two lines gone.
#[expect(clippy::unwrap_used, reason = "test helper")]
fn mutated() -> String {
    let mut out = Vec::new();
    for l in BASE.lines() {
        if l.contains("id: groups")
            || l.contains("{from: bulk,")
            || l.contains("{from: digest,  to: plan")
        {
            continue;
        }
        let l = l
            .replace("Ticket tracker (Excel)", "Ticket tracker 2 (Excel)")
            .replace(
                r#"{from: tracker, to: plan, label: "summary"}"#,
                r#"{from: tracker, to: plan, label: "rollup"}"#,
            );
        out.push(l);
    }
    let text = out.join("\n");
    let (head, tail) = text.split_once("edges:").unwrap();
    format!(
        "{head}  - {{id: fresh, kind: document, role: collector, label: \"New report\", sources: [rn]}}\nedges:\n  - {{from: fresh, to: engine, label: \"new\"}}{tail}"
    )
}

#[test]
fn equal_models_have_no_difference() {
    let m = parse(BASE);
    let d = diff::diff(&m, &m);
    assert!(d.is_empty());
    assert_eq!(d.text(), "");
}

#[test]
fn finds_added_removed_and_changed() {
    let d = diff::diff(&parse(BASE), &parse(&mutated()));
    let node = |id: &str| d.nodes.iter().find(|n| n.id == id).map(|n| &n.change);
    assert_eq!(node("fresh"), Some(&Change::Added));
    assert_eq!(node("groups"), Some(&Change::Removed));
    assert!(
        matches!(node("tracker"), Some(Change::Changed(f)) if f.iter().any(|x| x.field == "label"))
    );
    assert_eq!(d.nodes.len(), 3);
    let edge = |k: &str| d.edges.iter().find(|e| e.key == k).map(|e| &e.change);
    assert_eq!(edge("fresh>engine"), Some(&Change::Added));
    assert_eq!(edge("bulk>engine"), Some(&Change::Removed));
    assert_eq!(edge("digest>plan"), Some(&Change::Removed));
    assert!(
        matches!(edge("tracker>plan"), Some(Change::Changed(f)) if f.len() == 1 && f[0].field == "label")
    );
    assert_eq!(d.edges.len(), 4);
}

#[test]
fn source_and_edge_flags_count_as_changes() {
    let new = BASE
        .replace(r##"color: "#E69F00""##, r##"color: "#112233""##)
        .replace(
            r#"{from: digest, to: engine, label: "not covered", covered: false}"#,
            r#"{from: digest, to: engine, label: "not covered", style: dashed, width: 4}"#,
        );
    let d = diff::diff(&parse(BASE), &parse(&new));
    assert!(d.nodes.iter().any(|n| n.id == "wh"));
    let e = d.edges.iter().find(|e| e.key == "digest>engine");
    assert!(matches!(e.map(|e| &e.change), Some(Change::Changed(f)) if f.len() == 3));
}

#[test]
fn text_is_one_line_per_change() {
    let d = diff::diff(&parse(BASE), &parse(&mutated()));
    let text = d.text();
    assert_eq!(text.lines().count(), 7);
    assert!(text.contains("+ node fresh \"New report\"\n"));
    assert!(text.contains("- node groups \"Book club chat groups\"\n"));
    assert!(text.contains("~ node tracker: label "));
    assert!(text.contains("+ edge fresh>engine\n"));
    assert!(text.contains("- edge bulk>engine\n"));
    assert!(text.contains("~ edge tracker>plan: label "));
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn marked_svg(old: &Model, new: &Model) -> String {
    let (_, placed, _) = diff::layout_marked(old, new, "full", Orientation::Columns).unwrap();
    svg::render(&placed)
}

#[test]
fn picture_shows_every_mark_and_the_removed_box() {
    let svg = marked_svg(&parse(BASE), &parse(&mutated()));
    assert!(svg.contains(r#"data-id="groups""#), "removed box is drawn");
    assert!(svg.contains(r#"data-id="fresh""#));
    assert!(
        svg.contains(r#"data-from="bulk" data-to="engine""#),
        "removed line is drawn"
    );
    // 3 boxes + 4 lines + 3 legend entries, each with a badge; the strikethrough only on the removed box.
    assert_eq!(svg.matches(r#"class="diff-badge""#).count(), 3 + 4 + 3);
    assert_eq!(svg.matches(r#"class="diff-outline""#).count(), 3 + 3);
    assert_eq!(svg.matches(r#"class="diff-strike""#).count(), 1 + 1);
    assert_eq!(svg.matches(r#"class="diff-halo""#).count(), 4);
    assert!(svg.contains("додано") && svg.contains("видалено") && svg.contains("змінено"));
}

#[test]
fn equal_models_draw_exactly_the_plain_picture() {
    let m = parse(BASE);
    assert_eq!(
        marked_svg(&m, &m),
        render_svg(&m, "full").unwrap_or_default()
    );
}

#[test]
fn removed_container_and_source_are_merged_back() {
    let old = parse(
        r##"
title: "T"
groups:
  - {id: g, label: "G"}
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: b, kind: source, label: "B", color: "#009E73"}
  - {id: d, kind: document, role: collector, label: "D", sources: [a]}
  - {id: e, kind: document, role: collector, label: "E", sources: [b], group: g}
  - {id: o, kind: program, role: output, label: "O"}
edges:
  - {from: d, to: o}
  - {from: e, to: o}
"##,
    );
    let new = parse(
        r##"
title: "T"
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: d, kind: document, role: collector, label: "D", sources: [a]}
  - {id: o, kind: program, role: output, label: "O"}
edges:
  - {from: d, to: o}
"##,
    );
    let svg = marked_svg(&old, &new);
    assert!(svg.contains(r#"data-id="e""#) && svg.contains(r#"data-id="b""#));
    // Two removed boxes (e, b) and one removed line, plus the legend's sample.
    assert_eq!(svg.matches(r#"class="diff-strike""#).count(), 2 + 1);
}

/// [`SMALL`] with these lines from `d` to `o`.
fn with_lines(lines: &[&str]) -> Model {
    let list: String = lines
        .iter()
        .map(|l| format!("  - {{from: d, to: o, {l}}}\n"))
        .collect();
    parse(&SMALL.replace("  - {from: d, to: o, label: \"x\"}\n", &list))
}

#[test]
fn parallel_lines_are_compared_one_by_one() {
    let two = with_lines(&[r#"label: "x""#, r#"label: "y""#]);
    let relabeled = with_lines(&[r#"label: "x""#, r#"label: "z""#]);
    let first_gone = with_lines(&[r#"label: "y""#]);
    assert!(diff::diff(&two, &two).is_empty());
    assert_eq!(
        diff::diff(&two, &relabeled).text(),
        "~ edge d>o#2: label \"y\" -> \"z\"\n"
    );
    // The line that is left is the same line, whichever place it had; the key does not clash with it.
    assert_eq!(diff::diff(&two, &first_gone).text(), "- edge d>o#2\n");
    assert_eq!(diff::diff(&first_gone, &two).text(), "+ edge d>o\n");
}

#[test]
fn picture_marks_each_parallel_line() {
    let marks = |old: &Model, new: &Model| -> Vec<(String, Option<Mark>)> {
        let (_, placed, _) = diff::layout_marked(old, new, "full", Orientation::Columns)
            .unwrap_or_else(|e| panic!("{e}"));
        placed
            .edges
            .iter()
            .map(|e| (e.label.clone(), e.mark))
            .collect()
    };
    // Different looks: two drawn lines, only the gone one is marked.
    let two = with_lines(&[r#"label: "x""#, r#"label: "y", style: dashed"#]);
    let one = with_lines(&[r#"label: "x""#]);
    let mut got = marks(&two, &one);
    got.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        got,
        [
            ("x".to_owned(), None),
            ("y".to_owned(), Some(Mark::Removed))
        ]
    );
    // The same look: one drawn line for both, which changed.
    let same_look = with_lines(&[r#"label: "x""#, r#"label: "y""#]);
    assert_eq!(
        marks(&same_look, &one),
        [("x, y".to_owned(), Some(Mark::Changed))]
    );
}

#[test]
fn removed_source_of_a_kept_box_is_drawn() {
    let old = parse(
        r##"
title: "T"
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: b, kind: source, label: "B", color: "#009E73"}
  - {id: d, kind: document, role: collector, label: "D", sources: [a, b]}
  - {id: o, kind: program, role: output, label: "O"}
edges:
  - {from: d, to: o}
"##,
    );
    let new = parse(
        r##"
title: "T"
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: d, kind: document, role: collector, label: "D", sources: [a]}
  - {id: o, kind: program, role: output, label: "O"}
edges:
  - {from: d, to: o}
"##,
    );
    assert!(marked_svg(&old, &new).contains(r#"data-id="b""#));
}

#[test]
fn narrow_takes_two_valid_models_when_a_source_became_a_box() {
    let old = parse(
        r##"
title: "T"
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: b, kind: source, label: "B", color: "#009E73"}
  - {id: d, kind: document, role: collector, label: "D", sources: [a]}
  - {id: o, kind: program, role: output, label: "O"}
edges:
  - {from: d, to: o}
"##,
    );
    let new = parse(
        r##"
title: "T"
nodes:
  - {id: b, kind: source, label: "B", color: "#009E73"}
  - {id: a, kind: document, role: collector, label: "A", sources: [b]}
  - {id: o, kind: program, role: output, label: "O"}
edges:
  - {from: a, to: o}
"##,
    );
    let (old, new) = diff::narrow(&old, &new, &[], &[]).unwrap_or_else(|e| panic!("{e}"));
    let svg = marked_svg(&old, &new);
    assert!(svg.contains(r#"data-id="d""#), "the removed box is drawn");
}

/// A hook (the gate) sets `GIT_DIR` and friends; the scratch repos must not see them.
fn clean_git_env(cmd: &mut Command) {
    // A hook (the gate) sets `GIT_DIR` and friends; the scratch repos must not see them.
    for var in [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_COMMON_DIR",
        "GIT_PREFIX",
        "GIT_NAMESPACE",
    ] {
        cmd.env_remove(var);
    }
}

#[expect(clippy::unwrap_used, reason = "test helper")]
fn run(args: &[&str]) -> (i32, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas-diagram"));
    clean_git_env(&mut cmd);
    let out = cmd.args(args).output().unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

const SMALL: &str = r##"
title: "T"
nodes:
  - {id: a, kind: source, label: "A", color: "#E69F00"}
  - {id: d, kind: document, role: collector, label: "D", sources: [a]}
  - {id: o, kind: program, role: output, label: "O"}
edges:
  - {from: d, to: o, label: "x"}
"##;

#[expect(clippy::unwrap_used, reason = "test helper")]
fn write(dir: &Path, name: &str, text: &str) -> String {
    let p = dir.join(name);
    std::fs::write(&p, text).unwrap();
    p.display().to_string()
}

#[test]
fn cli_exit_code_is_0_when_equal_and_1_when_different() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let old = write(dir.path(), "old.yaml", SMALL);
    let same = write(dir.path(), "same.yaml", SMALL);
    let new = write(
        dir.path(),
        "new.yaml",
        &SMALL.replace(r#"label: "D""#, r#"label: "D2""#),
    );
    assert_eq!(
        run(&["diff", &old, &same, "--format", "text"]),
        (0, String::new())
    );
    let (code, out) = run(&["diff", &old, &new, "--format", "text"]);
    assert_eq!(code, 1);
    assert!(out.starts_with("~ node d: label "), "{out}");
    let svg = dir.path().join("d.svg");
    let (code, _) = run(&[
        "diff",
        &old,
        &new,
        "--format",
        "svg",
        "-o",
        &svg.display().to_string(),
    ]);
    assert_eq!(code, 0);
    let text = std::fs::read_to_string(svg).unwrap_or_default();
    assert!(text.contains("diff-outline"));
}

#[test]
fn cli_git_rev_compares_with_the_committed_file() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let git = |args: &[&str]| {
        let mut cmd = Command::new("git");
        clean_git_env(&mut cmd);
        let ok = cmd
            .arg("-C")
            .arg(dir.path())
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q"]);
    let file = write(dir.path(), "m.yaml", SMALL);
    git(&["add", "m.yaml"]);
    git(&["commit", "-q", "-m", "m"]);
    assert_eq!(run(&["diff", "--git-rev", "HEAD", &file]).0, 0);
    write(
        dir.path(),
        "m.yaml",
        &SMALL.replace("  - {from: d, to: o, label: \"x\"}\n", ""),
    );
    let (code, out) = run(&["diff", "--git-rev", "HEAD", &file]);
    assert_eq!(code, 1);
    assert_eq!(out, "- edge d>o\n");
}

#[test]
fn cli_git_rev_takes_a_revision_whose_files_are_deleted() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let git = |args: &[&str]| {
        let mut cmd = Command::new("git");
        clean_git_env(&mut cmd);
        let ok = cmd
            .arg("-C")
            .arg(dir.path())
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q"]);
    let old = SMALL.replace(
        r#"label: "D", sources: [a]"#,
        r#"label: "D", sources: [a], attachments: [{name: "n", file: n.txt}], parts: [{name: "p", format: text, example_file: e.txt, images: [i.png]}]"#,
    );
    let file = write(dir.path(), "m.yaml", &old);
    for name in ["n.txt", "e.txt", "i.png"] {
        write(dir.path(), name, "text");
    }
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "m"]);
    write(dir.path(), "m.yaml", SMALL);
    for name in ["n.txt", "e.txt", "i.png"] {
        std::fs::remove_file(dir.path().join(name)).unwrap_or_else(|e| panic!("{e}"));
    }
    let (code, out) = run(&["diff", "--git-rev", "HEAD", &file]);
    assert_eq!(code, 1);
    assert!(out.starts_with("~ node d: "), "{out}");
}

#[test]
fn cli_diff_takes_hide_fold_and_orientation() {
    let dir = tempfile::tempdir().unwrap_or_else(|e| panic!("tempdir: {e}"));
    let old = write(dir.path(), "old.yaml", SMALL);
    let new = write(
        dir.path(),
        "new.yaml",
        &SMALL.replace(
            "edges:",
            "  - {id: x, kind: document, role: collector, label: \"X\", sources: [a]}\nedges:",
        ),
    );
    let (code, all) = run(&["diff", &old, &new]);
    assert_eq!((code, all.as_str()), (1, "+ node x \"X\"\n"));
    // Hidden on both sides, the new box is no difference.
    let (code, hidden) = run(&["diff", &old, &new, "--hide", "x"]);
    assert_eq!((code, hidden.as_str()), (0, ""));
    let (code, _) = run(&["diff", &old, &new, "--fold", "nothing-here"]);
    assert_ne!(code, 0, "an unknown fold id is refused like in render");
    let (code, bands) = run(&[
        "diff",
        &old,
        &new,
        "--format",
        "svg",
        "--orientation",
        "bands",
    ]);
    assert_eq!(code, 0);
    let (_, cols) = run(&["diff", &old, &new, "--format", "svg"]);
    assert_ne!(bands, cols, "bands lay the picture out differently");
}
