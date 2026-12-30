//! Tests on the three phase-0 samples (copied under `tests/samples/`) and on small workspaces built per test.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use rstest::rstest;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use evocaslab_atlas::export;
use evocaslab_atlas::load::{self, Finding, Severity, Workspace};
use evocaslab_atlas::tags::{self, TagOptions};
use evocaslab_atlas::validate;

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/samples")
        .join(name)
}

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, text) in files {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }
}

const MANIFEST: &str = "format: atlas/0\nworkspace: t\nimports: [{package: o/ui@^1, as: ui}]\n";
const SYS: &str = "id: s\nkind: system\nname: S\n";
const WEB: &str = "id: s.web\nkind: container\nname: Web\nparent: s\ntech: Rust\n";
const DB: &str = "id: s.db\nkind: store\nname: DB\nparent: s\n";
const REL: &str = "id: s.web--reads--s.db\nfrom: s.web\nto: s.db\nlabel: reads\n";
const VIEW: &str = "id: v\ntitle: V\ninclude: [\"parent = s\"]\n";

fn base() -> Vec<(&'static str, &'static str)> {
    vec![
        ("atlas.yaml", MANIFEST),
        ("elements/s.yaml", SYS),
        ("elements/s.web.yaml", WEB),
        ("elements/s.db.yaml", DB),
        ("relations/s.web--reads--s.db.yaml", REL),
        ("views/v.yaml", VIEW),
    ]
}

fn check(files: &[(&str, &str)]) -> (Workspace, Vec<Finding>) {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), files);
    let (ws, mut findings) = load::load(dir.path()).unwrap();
    findings.extend(validate::validate(&ws));
    (ws, findings)
}

/// `base()` with one file replaced or added.
fn with(path: &'static str, text: &'static str) -> Vec<(&'static str, &'static str)> {
    let mut files: Vec<_> = base().into_iter().filter(|(p, _)| *p != path).collect();
    files.push((path, text));
    files
}

fn errors(findings: &[Finding]) -> Vec<String> {
    findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .map(ToString::to_string)
        .collect()
}

fn has(findings: &[Finding], needle: &str) -> bool {
    findings.iter().any(|f| f.to_string().contains(needle))
}

#[test]
fn the_three_samples_validate_clean() {
    for name in ["library", "shop", "notes"] {
        let (ws, mut findings) = load::load(&sample(name)).unwrap();
        findings.extend(validate::validate(&ws));
        assert!(findings.is_empty(), "{name}: {findings:?}");
    }
}

#[test]
fn a_small_valid_workspace_has_no_findings() {
    let (_, findings) = check(&base());
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn dangling_relation_end_says_how_to_fix() {
    let (_, f) = check(&with(
        "relations/s.web--reads--s.db.yaml",
        "id: s.web--reads--s.db\nfrom: s.web\nto: s.nope\n",
    ));
    assert!(
        has(
            &f,
            "to `s.nope` is not an element; add elements/s.nope.yaml"
        ),
        "{f:?}"
    );
}

#[test]
fn id_must_match_file_name_and_charset() {
    let (_, f) = check(&with(
        "elements/s.db.yaml",
        "id: s.cache\nkind: store\nname: C\nparent: s\n",
    ));
    assert!(
        has(
            &f,
            "does not match the file name; rename the file to elements/s.cache.yaml"
        ),
        "{f:?}"
    );
    let (_, f) = check(&with(
        "elements/s.db.yaml",
        "id: S.DB\nkind: store\nname: C\n",
    ));
    assert!(has(&f, "must use only a-z"), "{f:?}");
}

#[test]
fn duplicate_ids_are_reported() {
    let mut files = base();
    files.push(("elements/copy.yaml", WEB));
    let (_, f) = check(&files);
    assert!(has(&f, "duplicate element id `s.web`"), "{f:?}");
}

/// The element file `elements/s.db.yaml` replaced by `text`; the parse must fail and name that file.
fn assert_strict_failure(text: &'static str, needle: &str) {
    let (_, f) = check(&with("elements/s.db.yaml", text));
    assert!(
        f.iter().any(|x| x.file == "elements/s.db.yaml"
            && x.severity == Severity::Error
            && x.message.contains(needle)),
        "{needle}: {f:?}"
    );
}

#[test]
fn strict_yaml_refuses_duplicate_keys() {
    assert_strict_failure(
        "id: s.db\nkind: store\nname: DB\nname: Other\n",
        "duplicate",
    );
}

#[test]
fn strict_yaml_refuses_merge_keys_anchors_and_aliases() {
    assert_strict_failure(
        "id: s.db\nkind: store\nname: DB\ntags: &t [a]\nsources: []\n",
        "",
    );
    assert_strict_failure(
        "id: s.db\nkind: store\nname: DB\ndescription: &d text\ntech: *d\n",
        "",
    );
    assert_strict_failure("<<: {id: s.db}\nkind: store\nname: DB\n", "");
}

#[test]
fn strict_yaml_refuses_a_second_document() {
    assert_strict_failure("id: s.db\nkind: store\nname: DB\n---\nid: x\n", "");
}

#[test]
fn strict_yaml_reads_yes_as_text_never_as_a_boolean() {
    let (_, f) = check(&with(
        "elements/s.db.yaml",
        "id: s.db\nkind: store\nname: yes\n",
    ));
    assert!(f.is_empty(), "{f:?}");
    assert_strict_failure("id: no\nkind: store\nname: DB\n", "bool-like");
    let (_, f) = check(&with(
        "relations/s.web--reads--s.db.yaml",
        "id: s.web--reads--s.db\nfrom: s.web\nto: s.db\nasync: yes\n",
    ));
    assert!(
        f.iter()
            .any(|x| x.file == "relations/s.web--reads--s.db.yaml"
                && x.severity == Severity::Error),
        "{f:?}"
    );
}

#[rstest]
#[case::yes("yes")]
#[case::no("no")]
#[case::on("on")]
#[case::off("off")]
#[case::y("y")]
#[case::n("n")]
#[case::null_word("null")]
#[case::true_word("true")]
#[case::false_word("false")]
fn bool_like_ids_are_refused_even_when_quoted(#[case] word: &str) {
    let element: &'static str =
        Box::leak(format!("id: \"{word}\"\nkind: store\nname: X\n").into_boxed_str());
    let path: &'static str = Box::leak(format!("elements/{word}.yaml").into_boxed_str());
    let (_, f) = check(&with(path, element));
    assert!(has(&f, "bool-like"), "{word}: {f:?}");
}

#[test]
fn bad_kind_and_unknown_key_are_parse_errors_with_the_file() {
    let (_, f) = check(&with(
        "elements/s.db.yaml",
        "id: s.db\nkind: database\nname: DB\n",
    ));
    assert!(
        f.iter()
            .any(|x| x.file == "elements/s.db.yaml" && x.severity == Severity::Error),
        "{f:?}"
    );
    let (_, f) = check(&with(
        "elements/s.db.yaml",
        "id: s.db\nkind: store\nname: DB\ncolour: red\n",
    ));
    assert!(
        f.iter()
            .any(|x| x.file == "elements/s.db.yaml" && x.message.contains("colour")),
        "{f:?}"
    );
}

#[test]
fn parent_must_exist_and_not_loop() {
    let (_, f) = check(&with(
        "elements/s.db.yaml",
        "id: s.db\nkind: store\nname: DB\nparent: ghost\n",
    ));
    assert!(has(&f, "parent `ghost` is not an element"), "{f:?}");
    let (_, f) = check(&with(
        "elements/s.yaml",
        "id: s\nkind: system\nname: S\nparent: s.web\n",
    ));
    assert!(has(&f, "is its own ancestor"), "{f:?}");
}

#[test]
fn relation_id_must_follow_from_verb_to() {
    let (_, f) = check(&with(
        "relations/s.web--reads--s.db.yaml",
        "id: s.web--reads--s.db\nfrom: s.db\nto: s.web\n",
    ));
    assert!(has(&f, "must be `s.db--<verb>--s.web`"), "{f:?}");
}

#[test]
fn import_aliases_must_be_declared() {
    let ok = "id: s.web--calls--ui-kit\nfrom: s.web\nto: ui:kit\n";
    let (_, f) = check(&with("relations/s.web--calls--ui-kit.yaml", ok));
    assert!(errors(&f).iter().all(|e| !e.contains("alias")), "{f:?}");
    let bad = "id: x\nfrom: s.web\nto: zz:kit\n";
    let (_, f) = check(&with("relations/x.yaml", bad));
    assert!(has(&f, "import alias `zz`"), "{f:?}");
}

#[test]
fn views_are_checked() {
    let (_, f) = check(&with(
        "views/v.yaml",
        "id: v\ntitle: V\ninclude: [\"parent = ghost\", \"kind = box\", \"what\"]\n",
    ));
    assert!(has(&f, "unknown element `ghost`"), "{f:?}");
    assert!(has(&f, "unknown kind `box`"), "{f:?}");
    assert!(has(&f, "predicate `what` is not understood"), "{f:?}");
    let (_, f) = check(&with("views/v.yaml", "id: v\ntitle: V\n"));
    assert!(has(&f, "`include` is empty"), "{f:?}");
}

#[test]
fn calls_must_name_a_view() {
    let ghost = "id: s.web\nkind: container\nname: Web\nparent: s\ncalls: ghost\n";
    let (_, f) = check(&with("elements/s.web.yaml", ghost));
    assert!(has(&f, "`calls: ghost` names no view"), "{f:?}");
    let ok = "id: s.web\nkind: container\nname: Web\nparent: s\ncalls: v\n";
    let (_, f) = check(&with("elements/s.web.yaml", ok));
    assert!(!has(&f, "names no view"), "{f:?}");
}

#[test]
fn layout_with_unknown_ids_warns_and_unknown_view_fails() {
    let (_, f) = check(&with(
        "layout/v.yaml",
        "view: v\nnodes:\n  s.web: {x: 1, y: 2}\n  gone: {x: 3, y: 4}\n",
    ));
    assert!(
        f.iter()
            .any(|x| x.severity == Severity::Warning && x.message.contains("`gone`")),
        "{f:?}"
    );
    assert!(errors(&f).is_empty(), "{f:?}");
    let (_, f) = check(&with("layout/w.yaml", "view: w\nnodes: {}\n"));
    assert!(has(&f, "view `w` does not exist"), "{f:?}");
}

#[test]
fn wrong_format_and_bad_exports_fail() {
    let (_, f) = check(&with(
        "atlas.yaml",
        "format: atlas/9\nworkspace: t\nexports: [{package: p, version: 1.0.0, elements: [nope]}]\n",
    ));
    assert!(has(&f, "this atlas reads `atlas/0`"), "{f:?}");
    assert!(has(&f, "export `p` lists unknown element `nope`"), "{f:?}");
}

#[test]
fn findings_are_deterministic() {
    let files = with(
        "relations/s.web--reads--s.db.yaml",
        "id: q\nfrom: a\nto: b\n",
    );
    let (_, one) = check(&files);
    let (_, two) = check(&files);
    assert_eq!(one, two);
}

// ---------------------------------------------------------------- tags

fn tag_workspace(extra_element: &'static str) -> Vec<(&'static str, &'static str)> {
    let mut files = with(
        "views/v.yaml",
        "id: v\ntitle: V\ninclude: [\"parent = s\"]\ncovers:\n  - {kind: systemd-unit, match: \"t-*.service\"}\n  - {kind: compose-service, match: \"*\"}\n",
    );
    files.push(("elements/s.extra.yaml", extra_element));
    files
}

fn repo_with_code() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    write(
        repo.path(),
        &[
            ("crates/real/Cargo.toml", "[package]\nname = \"real\"\n"),
            ("web/src/db/.keep", ""),
            (
                "infra/services.yaml",
                "units:\n  - name: t-a.service\n  - name: t-b.service\n  - name: other.timer\n",
            ),
            (
                "compose.yaml",
                "services:\n  web:\n    image: x\n  db:\n    image: y\n",
            ),
        ],
    );
    repo
}

fn run_tags(files: &[(&str, &str)], repo: &Path) -> tags::TagReport {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), files);
    let (ws, _) = load::load(dir.path()).unwrap();
    let opts = TagOptions {
        repo_root: repo.to_path_buf(),
        services_file: repo.join("infra/services.yaml"),
        home: None,
    };
    tags::check_tags(&ws, &opts)
}

#[test]
fn tags_that_resolve_are_clean_and_uncovered_code_is_a_warning() {
    let repo = repo_with_code();
    let element = "id: s.extra\nkind: container\nname: X\nparent: s\nsources:\n  - {kind: crate, ref: crates/real}\n  - {kind: folder, ref: web/src/db}\n  - {kind: systemd-unit, ref: t-a.service}\n  - {kind: compose-service, ref: web}\n  - {kind: table, ref: users}\n";
    let report = run_tags(&tag_workspace(element), repo.path());
    assert!(
        report
            .findings
            .iter()
            .all(|f| f.severity != Severity::Error),
        "{:?}",
        report.findings
    );
    assert_eq!((report.checked, report.skipped), (4, 1));
    let warn: Vec<String> = report.findings.iter().map(ToString::to_string).collect();
    assert_eq!(warn.len(), 2, "{warn:?}");
    assert!(
        warn.iter()
            .any(|w| w.contains("systemd-unit `t-b.service` has no element")),
        "{warn:?}"
    );
    assert!(
        warn.iter()
            .any(|w| w.contains("compose-service `db` has no element")),
        "{warn:?}"
    );
    assert!(!warn.iter().any(|w| w.contains("other.timer")), "{warn:?}");
}

#[test]
fn tags_that_point_nowhere_are_errors_with_the_element() {
    let repo = repo_with_code();
    let element = "id: s.extra\nkind: container\nname: X\nparent: s\nsources:\n  - {kind: crate, ref: crates/gone}\n  - {kind: folder, ref: nope}\n  - {kind: systemd-unit, ref: missing.service}\n  - {kind: compose-service, ref: ghost}\n  - {kind: file, ref: ~/x}\n";
    let report = run_tags(&tag_workspace(element), repo.path());
    let errs = errors(&report.findings);
    assert_eq!(errs.len(), 5, "{errs:?}");
    assert!(
        errs.iter()
            .all(|e| e.contains("points nowhere") && e.contains("s.extra")),
        "{errs:?}"
    );
}

#[test]
fn a_path_glob_that_matches_no_file_is_an_error() {
    let repo = repo_with_code();
    let element = "id: s.extra\nkind: container\nname: X\nparent: s\npaths: [\"crates/deleted_*.rs\", \"missing_*.toml\", \"crates/re*\", \"compose*.yaml\", \"../no-such-atlas-folder/*.rs\"]\n";
    let errs = errors(&run_tags(&tag_workspace(element), repo.path()).findings);
    assert_eq!(errs.len(), 3, "{errs:?}");
    assert!(errs.iter().any(|e| e.contains("crates/deleted_*.rs")));
    assert!(errs.iter().any(|e| e.contains("missing_*.toml")));
    // Outside the repo nothing is walked, but a missing folder is still reported.
    assert!(errs.iter().any(|e| e.contains("no-such-atlas-folder")));
}

#[test]
fn repo_tags_resolve_through_the_configured_registry() {
    let repo = tempfile::tempdir().unwrap();
    write(
        repo.path(),
        &[
            (
                "catalogue/repos.txt",
                "https://git.example.org/acme/shelf.git\n",
            ),
            ("checkouts/acme/stock/.keep", ""),
            ("infra/services.yaml", "units: []\n"),
            ("lists/one.yaml", "url: https://git.example.org/acme/till\n"),
            // The old fixed layout: ignored once `repo-registry` is set.
            ("repos/acme/legacy/.keep", ""),
        ],
    );
    let element = "id: s.extra\nkind: container\nname: X\nparent: s\nsources:\n  - {kind: repo, ref: acme/shelf}\n  - {kind: repo, ref: acme/stock}\n  - {kind: repo, ref: acme/till}\n  - {kind: repo, ref: acme/legacy}\n";
    let mut files = tag_workspace(element);
    files.retain(|(p, _)| *p != "atlas.yaml");
    files.push((
        "atlas.yaml",
        "format: atlas/0\nworkspace: t\nimports: [{package: o/ui@^1, as: ui}]\nrepo-registry: [catalogue/repos.txt, checkouts, lists]\n",
    ));
    let errs = errors(&run_tags(&files, repo.path()).findings);
    assert_eq!(errs.len(), 1, "{errs:?}");
    assert!(errs[0].contains("acme/legacy"), "{errs:?}");

    // Unset, the default `[repos, registry/shared]` still applies.
    let errs = errors(&run_tags(&tag_workspace(element), repo.path()).findings);
    assert_eq!(errs.len(), 3, "{errs:?}");
    assert!(!errs.iter().any(|e| e.contains("acme/legacy")), "{errs:?}");
}

#[test]
fn missing_services_file_is_one_clear_error() {
    let repo = tempfile::tempdir().unwrap();
    let element = "id: s.extra\nkind: container\nname: X\nparent: s\nsources:\n  - {kind: systemd-unit, ref: a.service}\n";
    let report = run_tags(&tag_workspace(element), repo.path());
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.message.contains("cannot read") && f.message.contains("--services"))
    );
}

#[test]
fn glob_matching() {
    assert!(tags::glob_match("lib-*.service", "lib-web.service"));
    assert!(tags::glob_match("*", "anything"));
    assert!(tags::glob_match("a*b*c", "aXbYc"));
    assert!(tags::glob_match("exact", "exact"));
    assert!(!tags::glob_match("lib-*.service", "lib-web.timer"));
    assert!(!tags::glob_match("exact", "exactly"));
    assert!(!tags::glob_match("a*b", "ba"));
}

#[test]
fn the_library_sample_tags_resolve_against_its_repo() {
    let root = sample("library-repo");
    let (ws, _) = load::load(&sample("library")).unwrap();
    let opts = TagOptions {
        repo_root: root.clone(),
        services_file: root.join("infra/services.yaml"),
        home: Some(PathBuf::from("/nonexistent-home")),
    };
    let report = tags::check_tags(&ws, &opts);
    let errs = errors(&report.findings);
    // Only the machine-local file tag may be missing (the home folder is faked); every other tag is real.
    assert!(errs.iter().all(|e| e.contains("loans.db")), "{errs:?}");
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.severity == Severity::Warning),
        "services.yaml drift is reported"
    );
}

// ---------------------------------------------------------------- export

fn load_sample(name: &str) -> Workspace {
    load::load(&sample(name)).unwrap().0
}

/// Compare `got` with `tests/golden/<name>`; `UPDATE_GOLDEN` rewrites the file first.
fn assert_golden(name: &str, got: &str) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/golden")
        .join(name);
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        fs::write(&path, got).unwrap();
    }
    let want = fs::read_to_string(&path).unwrap();
    assert_eq!(
        got, want,
        "{name} changed; rerun with UPDATE_GOLDEN=1 and read the diff"
    );
}

#[test]
fn mermaid_matches_the_golden_file_and_is_deterministic() {
    let ws = load_sample("library");
    let text = export::mermaid(&ws, Some("lib-containers")).unwrap();
    assert_eq!(text, export::mermaid(&ws, Some("lib-containers")).unwrap());
    assert_golden("lib-containers.mmd", &text);
}

#[test]
fn likec4_matches_the_golden_file() {
    let ws = load_sample("library");
    let text = export::likec4(&ws, None).unwrap();
    assert_golden("library.c4", &text);
}

#[test]
fn mermaid_nests_children_in_a_shown_parent_and_dashes_async() {
    let files = [
        ("atlas.yaml", MANIFEST),
        ("elements/s.yaml", SYS),
        ("elements/s.web.yaml", WEB),
        ("elements/s.db.yaml", DB),
        (
            "relations/s.web--reads--s.db.yaml",
            "id: s.web--reads--s.db\nfrom: s.web\nto: s.db\nasync: true\n",
        ),
        (
            "views/v.yaml",
            "id: v\ntitle: V\ninclude: [\"kind = system\", \"parent = s\"]\ndirection: TB\n",
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &files);
    let (ws, _) = load::load(dir.path()).unwrap();
    let text = export::mermaid(&ws, None).unwrap();
    assert!(text.starts_with("%% view v\nflowchart TB\n"), "{text}");
    assert!(text.contains("subgraph n_s[\"S\"]"), "{text}");
    assert!(text.contains("n_s__web -.-> n_s__db"), "{text}");
    assert!(text.contains("n_s__db[(\"DB\")]"), "{text}");
}

#[test]
fn export_of_an_unknown_view_lists_the_known_ones() {
    let ws = load_sample("notes");
    let err = export::mermaid(&ws, Some("nope")).unwrap_err().to_string();
    assert!(err.contains("notes-containers"), "{err}");
}

#[test]
fn every_sample_exports_in_both_formats() {
    for name in ["library", "shop", "notes"] {
        let ws = load_sample(name);
        assert!(
            export::mermaid(&ws, None).unwrap().contains("flowchart"),
            "{name}: mermaid"
        );
        assert!(
            export::likec4(&ws, None).unwrap().contains("views {"),
            "{name}: likec4"
        );
    }
}

// ---------------------------------------------------------------- CLI

fn atlas(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn cli_validate_exit_codes() {
    let ok = atlas(&["validate", sample("library").to_str().unwrap()]);
    assert!(ok.status.success());
    assert!(String::from_utf8_lossy(&ok.stdout).contains("atlas validate ok: workspace library"));

    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &with(
            "elements/s.db.yaml",
            "id: s.db\nkind: store\nname: DB\nparent: ghost\n",
        ),
    );
    let bad = atlas(&["validate", dir.path().to_str().unwrap()]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad.stderr).contains("error: elements/s.db.yaml"));

    let missing = atlas(&["validate", "/nonexistent-atlas-dir"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("atlas.yaml"));

    assert_eq!(atlas(&["bogus"]).status.code(), Some(2));
}

#[test]
fn cli_check_tags_strict_fails_on_drift() {
    let root = sample("library-repo");
    let lib = sample("library");
    let args = [
        "check-tags",
        lib.to_str().unwrap(),
        "--repo-root",
        root.to_str().unwrap(),
    ];
    // The sample's one machine-local file lives under the faked home folder.
    let home = tempfile::tempdir().unwrap();
    fs::create_dir_all(home.path().join(".local/state/library")).unwrap();
    fs::write(home.path().join(".local/state/library/loans.db"), "").unwrap();
    let run = |extra: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas"))
            .args(args)
            .args(extra)
            .env("HOME", home.path())
            .output()
            .unwrap()
    };
    let relaxed = run(&[]);
    assert!(
        relaxed.status.success(),
        "{}",
        String::from_utf8_lossy(&relaxed.stderr)
    );
    let strict = run(&["--strict"]);
    assert_eq!(strict.status.code(), Some(1));
}

#[test]
fn cli_export_prints_the_chart() {
    let out = atlas(&[
        "export",
        "mermaid",
        sample("notes").to_str().unwrap(),
        "--view",
        "notes-containers",
    ]);
    assert!(out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).starts_with("flowchart LR\n"));
}

// ---------------------------------------------------------------- evocaslab-atlas-diagram export

/// Parse the text with `evocaslab-atlas-diagram`'s own loader, validate it and render it.
fn assert_diagram_renders(text: &str) -> evocaslab_atlas_diagram::model::Model {
    let model = evocaslab_atlas_diagram::model::Model::parse(text).unwrap();
    let problems = evocaslab_atlas_diagram::validate::validate(&model);
    assert!(problems.is_empty(), "{problems:?}\n{text}");
    evocaslab_atlas_diagram::render_svg(&model, evocaslab_atlas_diagram::model::FULL_VIEW).unwrap();
    model
}

#[test]
fn every_sample_view_exports_to_a_diagram_model_that_validates_and_renders() {
    for name in ["library", "notes", "shop"] {
        let ws = load_sample(name);
        assert_eq!(ws.views.len(), 1, "{name}");
        for view in &ws.views {
            let (text, _) = export::diagram_model(&ws, &view.value.id).unwrap();
            let again = export::diagram_model(&ws, &view.value.id).unwrap().0;
            assert_eq!(text, again, "{name}: deterministic");
            let model = assert_diagram_renders(&text);
            assert!(!model.nodes.is_empty(), "{name}");
        }
    }
}

#[test]
fn every_sample_view_reads_well_in_the_layers_layout() {
    use evocaslab_atlas_diagram::layout::{self, Density, Orientation};
    for name in ["library", "notes", "shop"] {
        let ws = load_sample(name);
        for view in &ws.views {
            let (text, _) = export::diagram_model(&ws, &view.value.id).unwrap();
            let model = assert_diagram_renders(&text);
            let l = layout::layout_in(
                &model,
                evocaslab_atlas_diagram::model::FULL_VIEW,
                Density::Normal,
                Orientation::Layers,
            )
            .unwrap();
            for (i, a) in l.nodes.iter().enumerate() {
                for b in &l.nodes[i + 1..] {
                    let (r, s) = (a.rect, b.rect);
                    let apart = r.x + r.w <= s.x
                        || s.x + s.w <= r.x
                        || r.y + r.h <= s.y
                        || s.y + s.h <= r.y;
                    assert!(apart, "{name}: {} overlaps {}", a.id, b.id);
                }
            }
            let crossings = layout::crossings(&l);
            assert!(crossings <= 15, "{name}: {crossings} crossings in Layers");
        }
    }
}

#[test]
fn diagram_export_matches_the_golden_file() {
    let ws = load_sample("library");
    let (text, notes) = export::diagram_model(&ws, "lib-containers").unwrap();
    assert_eq!(notes.dropped_relations.len(), 0);
    assert_golden("lib-containers.diagram.yaml", &text);
}

#[test]
fn diagram_export_maps_parents_stores_async_and_unknown_views() {
    let files = [
        ("atlas.yaml", MANIFEST),
        ("elements/s.yaml", SYS),
        ("elements/s.web.yaml", WEB),
        ("elements/s.db.yaml", DB),
        (
            "elements/u.yaml",
            "id: u\nkind: person\nname: \"User \\\"U\\\"\"\n",
        ),
        (
            "relations/s.web--reads--s.db.yaml",
            "id: s.web--reads--s.db\nfrom: s.web\nto: s.db\nlabel: reads\ntech: SQL\nasync: true\n",
        ),
        (
            "relations/u--uses--s.web.yaml",
            "id: u--uses--s.web\nfrom: u\nto: s.web\n",
        ),
        (
            "relations/u--uses--s.yaml",
            "id: u--uses--s\nfrom: u\nto: s\n",
        ),
        (
            "views/v.yaml",
            "id: v\ntitle: V\ninclude: [\"kind = system\", \"parent = s\", \"kind = person\"]\n",
        ),
    ];
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &files);
    let ws = load::load(dir.path()).unwrap().0;
    let (text, notes) = export::diagram_model(&ws, "v").unwrap();
    // A relation that ends at a frame is drawn up to its border: its end is the first box inside, plus `to_frame`.
    assert_eq!(notes.dropped_relations, Vec::<String>::new());
    let model = assert_diagram_renders(&text);
    let framed = model.edges.iter().find(|e| e.to_frame.is_some()).unwrap();
    assert_eq!(
        (framed.from.as_str(), framed.to_frame.as_deref()),
        ("u", Some("s"))
    );
    assert_eq!(model.groups.len(), 1);
    assert_eq!(model.groups[0].id, "s");
    let db = model.nodes.iter().find(|n| n.id == "s.db").unwrap();
    assert_eq!(db.group.as_deref(), Some("s"));
    assert_eq!(db.kind, evocaslab_atlas_diagram::model::Kind::Datum);
    let edge = model.edges.iter().find(|e| e.to == "s.db").unwrap();
    assert_eq!(edge.label, "reads [SQL]");
    assert_eq!(
        edge.style,
        Some(evocaslab_atlas_diagram::model::LineStyle::Dotted)
    );
    assert!(matches!(
        export::diagram_model(&ws, "nope"),
        Err(export::ExportError::UnknownView { .. })
    ));
}

#[test]
fn a_workspace_read_from_texts_equals_the_one_read_from_disk() {
    let dir = sample("library");
    let (disk, _) = load::load(&dir).unwrap();
    let mut files: Vec<(String, String)> = Vec::new();
    for sub in ["elements", "relations", "views", "layout"] {
        for entry in fs::read_dir(dir.join(sub)).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap().to_owned();
            files.push((format!("{sub}/{name}"), fs::read_to_string(&path).unwrap()));
        }
    }
    files.push((
        "atlas.yaml".to_owned(),
        fs::read_to_string(dir.join("atlas.yaml")).unwrap(),
    ));
    let (mem, findings) = load::load_texts(&files).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    assert_eq!(mem.elements, disk.elements);
    assert_eq!(mem.relations, disk.relations);
    assert_eq!(mem.views, disk.views);
    assert_eq!(mem.layouts, disk.layouts);
    load::load_texts(&[]).unwrap_err();
}

// ---------------------------------------------------------------- render

#[test]
fn a_container_whose_tech_names_a_database_gets_the_database_shape() {
    let files = [
        ("atlas.yaml", MANIFEST),
        ("elements/s.yaml", SYS),
        ("elements/s.web.yaml", WEB),
        (
            "elements/s.pg.yaml",
            "id: s.pg\nkind: container\nname: PG\nparent: s\ntech: PostgreSQL 18\n",
        ),
        (
            "relations/s.web--reads--s.pg.yaml",
            "id: s.web--reads--s.pg\nfrom: s.web\nto: s.pg\n",
        ),
        ("views/v.yaml", VIEW),
    ];
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &files);
    let ws = load::load(dir.path()).unwrap().0;
    let (text, _) = export::diagram_model(&ws, "v").unwrap();
    let model = assert_diagram_renders(&text);
    let pg = model.nodes.iter().find(|n| n.id == "s.pg").unwrap();
    assert_eq!(pg.kind, evocaslab_atlas_diagram::model::Kind::Datum);
    let web = model.nodes.iter().find(|n| n.id == "s.web").unwrap();
    assert_eq!(web.kind, evocaslab_atlas_diagram::model::Kind::Program);
}

#[test]
fn a_c4_containers_view_with_a_database_shows_no_time_not_stated_badge() {
    use evocaslab_atlas::render::{Format, render_view};
    let files = [
        ("atlas.yaml", MANIFEST),
        ("elements/s.yaml", SYS),
        ("elements/s.web.yaml", WEB),
        (
            "elements/s.pg.yaml",
            "id: s.pg\nkind: container\nname: PG\nparent: s\ntech: PostgreSQL 18\n",
        ),
        (
            "relations/s.web--reads--s.pg.yaml",
            "id: s.web--reads--s.pg\nfrom: s.web\nto: s.pg\n",
        ),
        ("views/v.yaml", VIEW),
    ];
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), &files);
    let ws = load::load(dir.path()).unwrap().0;
    let (svg, _) = render_view(&ws, "v", Format::Svg).unwrap();
    assert!(svg.contains("PG"), "the database box is drawn");
    assert!(!svg.contains("час не вказано") && !svg.contains("time not stated"));
}

#[test]
fn render_draws_every_sample_view_as_svg_and_as_the_interactive_page() {
    use evocaslab_atlas::render::{Format, render_view};
    for name in ["library", "notes", "shop"] {
        let ws = load_sample(name);
        for view in &ws.views {
            let (svg, _) = render_view(&ws, &view.value.id, Format::Svg).unwrap();
            assert!(svg.starts_with("<svg"), "{name}: not an svg");
            let (page, _) = render_view(&ws, &view.value.id, Format::Html).unwrap();
            assert!(page.starts_with("<!doctype html>"), "{name}: not a page");
            assert!(page.contains("const ORI0=\"layers\""), "{name}: not layers");
        }
    }
    let ws = load_sample("library");
    assert!(
        render_view(&ws, "nope", Format::Svg)
            .unwrap_err()
            .contains("nope")
    );
}

#[test]
fn cli_render_writes_the_page_and_the_svg() {
    let dir = tempfile::tempdir().unwrap();
    let ws = sample("shop");
    let page = dir.path().join("v.html");
    let ok = atlas(&[
        "render",
        "shop-containers",
        ws.to_str().unwrap(),
        "-o",
        page.to_str().unwrap(),
    ]);
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
    assert!(String::from_utf8_lossy(&ok.stdout).contains("v.html"));
    assert!(
        fs::read_to_string(&page)
            .unwrap()
            .contains("Shop containers")
    );
    let svg = atlas(&[
        "render",
        "shop-containers",
        ws.to_str().unwrap(),
        "--format",
        "svg",
    ]);
    assert!(String::from_utf8_lossy(&svg.stdout).starts_with("<svg"));
    let bad = atlas(&["render", "nope", ws.to_str().unwrap()]);
    assert_eq!(bad.status.code(), Some(1));
}
