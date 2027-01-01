//! Tests of the DDD context views: model checks, glossary and homonyms, the generated context-map tables, the drift
//! query.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use std::fs;
use std::path::Path;
use std::process::Command;

use evocaslab_atlas::context;
use evocaslab_atlas::drift;
use evocaslab_atlas::load::{self, Severity, Workspace};

const CTX_A: &str = "id: ctx.a\nkind: system\nname: Alpha\ntags: [context]\nsources:\n  - {kind: folder, ref: a}\npaths: [a]\nglossary:\n  - {term: Session, meaning: \"a sign-in\"}\n  - {term: item, meaning: \"a task\"}\n";
const CTX_B: &str = "id: ctx.b\nkind: system\nname: Beta\ntags: [context]\nsources:\n  - {kind: folder, ref: b}\npaths: [b]\nglossary:\n  - {term: session, meaning: \"a Claude Code run\"}\n  - {term: item, meaning: \"a task\"}\n";

fn files(extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = vec![
        (
            "atlas.yaml".into(),
            "format: atlas/0\nworkspace: t\n".into(),
        ),
        ("elements/ctx.a.yaml".into(), CTX_A.into()),
        ("elements/ctx.b.yaml".into(), CTX_B.into()),
        (
            "views/v.yaml".into(),
            "id: v\ntitle: V\nstyle: context\ninclude: [\"tag = context\"]\n".into(),
        ),
    ];
    v.extend(
        extra
            .iter()
            .map(|(p, t)| ((*p).to_owned(), (*t).to_owned())),
    );
    v
}

fn ws(extra: &[(&str, &str)]) -> (Workspace, Vec<load::Finding>) {
    load::load_texts(&files(extra)).unwrap()
}

const REL: (&str, &str) = (
    "relations/ctx.a--reads--ctx.b.yaml",
    "id: ctx.a--reads--ctx.b\nfrom: ctx.a\nto: ctx.b\nlabel: reads\npattern: conformist\nthrough: \"a/x.py\"\nsmell: S1\n",
);

fn validate(extra: &[(&str, &str)]) -> Vec<(Severity, String)> {
    let (w, mut f) = ws(extra);
    f.extend(evocaslab_atlas::validate::validate(&w));
    f.into_iter().map(|x| (x.severity, x.message)).collect()
}

#[test]
fn a_clean_context_model_validates() {
    let found = validate(&[REL]);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn context_needs_sources_and_warns_without_paths() {
    let bare = "id: ctx.c\nkind: system\nname: C\ntags: [context]\n";
    let found = validate(&[("elements/ctx.c.yaml", bare)]);
    assert!(
        found
            .iter()
            .any(|(s, m)| *s == Severity::Error && m.contains("no `sources:`")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|(s, m)| *s == Severity::Warning && m.contains("no `paths:`")),
        "{found:?}"
    );
}

#[test]
fn glossary_rejects_duplicates_and_empty_entries() {
    let dup = "id: ctx.c\nkind: system\nname: C\ntags: [context]\nsources:\n  - {kind: folder, ref: c}\npaths: [c]\nglossary:\n  - {term: Tool, meaning: x}\n  - {term: tool, meaning: y}\n  - {term: empty, meaning: \"\"}\n";
    let found = validate(&[("elements/ctx.c.yaml", dup)]);
    assert!(
        found.iter().any(|(_, m)| m.contains("lists `tool` twice")),
        "{found:?}"
    );
    assert!(
        found
            .iter()
            .any(|(_, m)| m.contains("empty term or meaning")),
        "{found:?}"
    );
}

#[test]
fn pattern_belongs_between_contexts_and_is_expected_there() {
    let plain = "id: p\nkind: person\nname: P\n";
    let bad = "id: p--uses--ctx.a\nfrom: p\nto: ctx.a\npattern: conformist\n";
    let found = validate(&[
        ("elements/p.yaml", plain),
        ("relations/p--uses--ctx.a.yaml", bad),
    ]);
    assert!(
        found.iter().any(|(s, m)| *s == Severity::Error
            && m.contains("`pattern` is for a relation between two contexts")),
        "{found:?}"
    );
    let none = (
        "relations/ctx.a--reads--ctx.b.yaml",
        "id: ctx.a--reads--ctx.b\nfrom: ctx.a\nto: ctx.b\n",
    );
    let found = validate(&[none]);
    assert!(
        found
            .iter()
            .any(|(s, m)| *s == Severity::Warning && m.contains("names no `pattern`")),
        "{found:?}"
    );
}

#[test]
fn unknown_pattern_words_are_refused() {
    let bad = (
        "relations/ctx.a--reads--ctx.b.yaml",
        "id: ctx.a--reads--ctx.b\nfrom: ctx.a\nto: ctx.b\npattern: friendship\n",
    );
    let refused = match load::load_texts(&files(&[bad])) {
        Err(_) => true,
        Ok((_, f)) => f.iter().any(|x| x.severity == Severity::Error),
    };
    assert!(refused, "an unknown pattern must be an error");
}

#[test]
fn homonyms_list_a_word_with_two_meanings_only() {
    let (w, _) = ws(&[REL]);
    let h = context::homonyms(&w);
    assert_eq!(h.len(), 1, "{h:?}");
    assert_eq!(h[0].term.to_lowercase(), "session");
    assert_eq!(
        h[0].meanings,
        [
            ("ctx.a".to_owned(), "a sign-in".to_owned()),
            ("ctx.b".to_owned(), "a Claude Code run".to_owned())
        ]
    );
}

#[test]
fn glossary_html_sits_in_a_rendered_context_view() {
    let (w, _) = ws(&[REL]);
    let html = context::glossary_html(&w);
    assert!(
        html.contains("means different things") && html.contains("a Claude Code run"),
        "{html}"
    );
    let dir = tempfile::tempdir().unwrap();
    write_all(dir.path(), &files(&[REL]));
    let out = Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas"))
        .args(["render", "v"])
        .arg(dir.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let page = String::from_utf8_lossy(&out.stdout);
    assert!(
        page.contains("atlas-glossary") && page.contains("a sign-in"),
        "glossary missing from the page"
    );
}

#[test]
fn blocks_have_one_row_per_context_and_relation() {
    let (w, _) = ws(&[REL]);
    let b = context::blocks(&w);
    assert!(b["contexts"].contains("**Alpha**") && b["contexts"].contains("**Beta**"));
    assert!(b["relations"].contains("conformist") && b["relations"].contains("S1"));
    assert!(b["glossary"].contains("| Alpha | Session | a sign-in |"));
}

const PAGE: &str = "# Map\n\n<!-- atlas:contexts begin -->\nold\n<!-- atlas:contexts end -->\n\nprose\n\n<!-- atlas:relations begin -->\n<!-- atlas:relations end -->\n<!-- atlas:glossary begin -->\n<!-- atlas:glossary end -->\n";

#[test]
fn the_doc_is_written_from_the_model_and_then_checked() {
    let (w, _) = ws(&[REL]);
    assert_eq!(
        context::check_doc(&w, "p.md", PAGE).len(),
        1,
        "stale page must fail"
    );
    let fresh = context::write_doc(&w, PAGE).unwrap();
    assert!(
        fresh.contains("prose") && !fresh.contains("\nold\n"),
        "{fresh}"
    );
    assert_eq!(context::check_doc(&w, "p.md", &fresh).len(), 0);
    assert_eq!(
        context::write_doc(&w, &fresh).unwrap(),
        fresh,
        "writing is idempotent"
    );
    let (w2, _) = ws(&[]);
    assert_eq!(
        context::check_doc(&w2, "p.md", &fresh).len(),
        1,
        "a changed model makes the page stale"
    );
}

#[test]
fn a_page_without_markers_is_an_error() {
    let (w, _) = ws(&[REL]);
    let err = context::write_doc(&w, "# nothing\n").unwrap_err();
    assert!(err.contains("marker"), "{err}");
}

fn write_all(root: &Path, files: &[(String, String)]) {
    for (path, text) in files {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }
}

/// A repo: context A owns `a/` (a Python module, a Rust file, a Cargo crate), B owns `b/`.
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write_all(
        dir.path(),
        &[
            ("a/caller_one.py".into(), "import helper_beta\n".into()),
            (
                "a/caller_two.sh".into(),
                "run \"$ROOT/b/other_script.py\"\n".into(),
            ),
            ("b/helper_beta.py".into(), "X = 1\n".into()),
            ("b/other_script.py".into(), "Y = 2\n".into()),
            ("b/self_only.py".into(), "import helper_beta\n".into()),
        ],
    );
    dir
}

fn scan(extra: &[(&str, &str)], root: &Path) -> Vec<drift::Coupling> {
    let (w, _) = ws(extra);
    drift::scan(&w, root)
}

#[test]
fn drift_finds_python_imports_and_path_references() {
    let repo = repo();
    let found = scan(&[], repo.path());
    assert_eq!(found.len(), 1, "{found:?}");
    let c = &found[0];
    assert_eq!((c.from.as_str(), c.to.as_str()), ("ctx.a", "ctx.b"));
    assert!(!c.declared);
    assert_eq!(c.total, 2);
    assert!(c.evidence.iter().any(|e| e == "a/caller_one.py:1"), "{c:?}");
    assert!(c.evidence.iter().any(|e| e == "a/caller_two.sh:1"), "{c:?}");
    let text = drift::to_text(&found, "all");
    assert!(
        text.contains("1 undeclared") && text.contains("declare a relation ctx.a--<verb>--ctx.b"),
        "{text}"
    );
    let json = drift::to_json(&found, "all");
    assert_eq!(json["undeclared"][0]["to"], "ctx.b");
}

#[test]
fn a_declared_relation_silences_the_finding_but_only_in_its_direction() {
    let repo = repo();
    let found = scan(&[REL], repo.path());
    assert!(found[0].declared);
    assert_eq!(drift::undeclared(&found, "all").len(), 0);
    // the reverse direction is not declared by a non-symmetric pattern
    let rev = (
        "relations/ctx.b--reads--ctx.a.yaml",
        "id: ctx.b--reads--ctx.a\nfrom: ctx.b\nto: ctx.a\npattern: conformist\n",
    );
    let found = scan(&[rev], repo.path());
    assert!(!found[0].declared);
    // a shared kernel is symmetric
    let sym = (
        "relations/ctx.b--shares--ctx.a.yaml",
        "id: ctx.b--shares--ctx.a\nfrom: ctx.b\nto: ctx.a\npattern: shared-kernel\n",
    );
    assert!(scan(&[sym], repo.path())[0].declared);
}

#[test]
fn drift_filters_by_context() {
    let repo = repo();
    let found = scan(&[], repo.path());
    assert_eq!(drift::undeclared(&found, "ctx.a").len(), 1);
    assert_eq!(drift::undeclared(&found, "ctx.b").len(), 0);
    let found = scan(&[REL], repo.path());
    assert!(drift::to_text(&found, "ctx.a").contains("; 1 declared"));
    assert!(drift::to_text(&found, "ctx.b").contains("; 0 declared"));
    assert_eq!(drift::to_json(&found, "ctx.a")["declared"], 1);
    assert_eq!(drift::to_json(&found, "ctx.b")["declared"], 0);
}

#[test]
fn a_file_belongs_to_the_context_with_the_narrowest_path() {
    let dir = tempfile::tempdir().unwrap();
    write_all(
        dir.path(),
        &[
            ("lib/caller_one.py".into(), "import helper_beta\n".into()),
            ("lib/pay/helper_beta.py".into(), "X = 1\n".into()),
        ],
    );
    // The broad context sorts first.
    let broad = "id: ctx.a\nkind: system\nname: A\ntags: [context]\nsources:\n  - {kind: folder, ref: lib}\npaths: [lib]\n";
    let narrow = "id: ctx.b\nkind: system\nname: B\ntags: [context]\nsources:\n  - {kind: folder, ref: lib/pay}\npaths: [lib/pay]\n";
    let (w, _) = load::load_texts(&[
        (
            "atlas.yaml".into(),
            "format: atlas/0\nworkspace: t\n".into(),
        ),
        ("elements/ctx.a.yaml".into(), broad.into()),
        ("elements/ctx.b.yaml".into(), narrow.into()),
    ])
    .unwrap();
    let found = drift::scan(&w, dir.path());
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].from.as_str(), found[0].to.as_str()),
        ("ctx.a", "ctx.b")
    );
}

#[test]
fn drift_reads_renamed_and_target_dependencies_under_a_commented_header() {
    let dir = tempfile::tempdir().unwrap();
    write_all(
        dir.path(),
        &[
            (
                "Cargo.toml".into(),
                "[workspace.dependencies]\nshared = { package = \"delta\", path = \"crates/delta\" }\n".into(),
            ),
            (
                "crates/alpha/Cargo.toml".into(),
                concat!(
                    "[package]\nname = \"alpha\"\n\n",
                    "[dependencies] # runtime\n",
                    "other = { package = \"beta\", path = \"../beta\" }\n",
                    "shared.workspace = true\n\n",
                    "[target.'cfg(unix)'.dependencies]\n",
                    "gamma = { path = \"../gamma\" }\n\n",
                    "[dev-dependencies]\n",
                    "epsilon = { path = \"../epsilon\" }\n",
                )
                .into(),
            ),
            ("crates/beta/Cargo.toml".into(), "[package]\nname = \"beta\"\n".into()),
            ("crates/gamma/Cargo.toml".into(), "[package]\nname = \"gamma\"\n".into()),
            ("crates/delta/Cargo.toml".into(), "[package]\nname = \"delta\"\n".into()),
            ("crates/epsilon/Cargo.toml".into(), "[package]\nname = \"epsilon\"\n".into()),
        ],
    );
    let files: Vec<(String, String)> = std::iter::once((
        "atlas.yaml".to_owned(),
        "format: atlas/0\nworkspace: t\n".to_owned(),
    ))
    .chain(["alpha", "beta", "gamma", "delta", "epsilon"].map(|n| {
        (
            format!("elements/ctx.{n}.yaml"),
            format!(
                "id: ctx.{n}\nkind: system\nname: {n}\ntags: [context]\nsources:\n  - {{kind: crate, ref: {n}}}\npaths: [crates/{n}]\n"
            ),
        )
    }))
    .collect();
    let (w, _) = load::load_texts(&files).unwrap();
    let found = drift::scan(&w, dir.path());
    let to: Vec<(&str, &[String])> = found
        .iter()
        .map(|c| (c.to.as_str(), c.evidence.as_slice()))
        .collect();
    let at = |line: usize| vec![format!("crates/alpha/Cargo.toml:{line}")];
    let want = [
        ("ctx.beta", at(5)),
        ("ctx.delta", at(6)),
        ("ctx.gamma", at(9)),
    ];
    assert_eq!(to.len(), want.len(), "{found:?}");
    for ((id, evidence), (want_id, want_evidence)) in to.into_iter().zip(&want) {
        assert_eq!((id, evidence), (*want_id, want_evidence.as_slice()));
    }
}

#[test]
fn drift_reads_cargo_dependencies_between_crates() {
    let dir = tempfile::tempdir().unwrap();
    write_all(
        dir.path(),
        &[
            ("crates/alpha/Cargo.toml".into(), "[package]\nname = \"alpha\"\n\n[dependencies]\nbeta = { path = \"../beta\" }\nserde = \"1\"\n".into()),
            ("crates/beta/Cargo.toml".into(), "[package]\nname = \"beta\"\n\n[dependencies]\n".into()),
        ],
    );
    let a = "id: ctx.a\nkind: system\nname: A\ntags: [context]\nsources:\n  - {kind: crate, ref: alpha}\npaths: [crates/alpha]\n";
    let b = "id: ctx.b\nkind: system\nname: B\ntags: [context]\nsources:\n  - {kind: crate, ref: beta}\npaths: [crates/beta]\n";
    let (w, _) = load::load_texts(&[
        (
            "atlas.yaml".into(),
            "format: atlas/0\nworkspace: t\n".into(),
        ),
        ("elements/ctx.a.yaml".into(), a.into()),
        ("elements/ctx.b.yaml".into(), b.into()),
    ])
    .unwrap();
    let found = drift::scan(&w, dir.path());
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].evidence, ["crates/alpha/Cargo.toml:5"]);
    assert_eq!(
        (found[0].from.as_str(), found[0].to.as_str()),
        ("ctx.a", "ctx.b")
    );
}

fn atlas(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn the_cli_exits_1_on_strict_drift_and_0_once_declared() {
    let repo = repo();
    let model = tempfile::tempdir().unwrap();
    write_all(model.path(), &files(&[]));
    let (m, r) = (
        model.path().to_str().unwrap(),
        repo.path().to_str().unwrap(),
    );
    let plain = atlas(&["query", "drift", "all", m, "--repo-root", r]);
    assert!(plain.status.success());
    assert!(String::from_utf8_lossy(&plain.stdout).contains("1 undeclared"));
    let strict = atlas(&["query", "drift", "all", m, "--repo-root", r, "--strict"]);
    assert_eq!(strict.status.code(), Some(1));
    write_all(model.path(), &[(REL.0.to_owned(), REL.1.to_owned())]);
    let fixed = atlas(&[
        "query",
        "drift",
        "all",
        m,
        "--repo-root",
        r,
        "--strict",
        "--json",
    ]);
    assert!(
        fixed.status.success(),
        "{}",
        String::from_utf8_lossy(&fixed.stdout)
    );
    assert!(String::from_utf8_lossy(&fixed.stdout).contains("\"declared\":1"));
    let json: serde_json::Value = serde_json::from_slice(&fixed.stdout).unwrap();
    assert_eq!(json["schema_version"], 1);
}

#[test]
fn the_cli_checks_and_writes_the_page() {
    let model = tempfile::tempdir().unwrap();
    write_all(model.path(), &files(&[REL]));
    let page = model.path().join("page.md");
    fs::write(&page, PAGE).unwrap();
    let (m, p) = (model.path().to_str().unwrap(), page.to_str().unwrap());
    let stale = atlas(&["context-map", m, "--page", p]);
    assert_eq!(stale.status.code(), Some(1));
    // The hint names the flags the CLI takes (it once said `--write <file>`, which clap refuses).
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&stale.stdout),
        String::from_utf8_lossy(&stale.stderr)
    );
    assert!(
        said.contains("`evocaslab-atlas context-map <workspace> --page <file> --write`"),
        "hint must name the installed program and flags: {said}"
    );
    assert!(
        atlas(&["context-map", m, "--page", p, "--write"])
            .status
            .success()
    );
    assert!(atlas(&["context-map", m, "--page", p]).status.success());
}
