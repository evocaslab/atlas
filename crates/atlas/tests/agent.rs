//! Tests of `atlas query`, `atlas summary` and `atlas diff` (library and binary).

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use evocaslab_atlas::agent::{self, Answer, Question};
use evocaslab_atlas::diff;
use evocaslab_atlas::load::{self, Workspace};

fn sample(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/samples")
        .join(name)
}

fn atlas(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas"))
        .args(args)
        .output()
        .unwrap()
}

const FILES: [(&str, &str); 9] = [
    ("atlas.yaml", "format: atlas/0\nworkspace: t\n"),
    ("elements/s.yaml", "id: s\nkind: system\nname: S\n"),
    (
        "elements/s.web.yaml",
        "id: s.web\nkind: container\nname: Web\nparent: s\ntech: Rust\n",
    ),
    (
        "elements/s.db.yaml",
        "id: s.db\nkind: store\nname: DB\nparent: s\n",
    ),
    ("elements/u.yaml", "id: u\nkind: person\nname: User\n"),
    (
        "relations/s.web--reads--s.db.yaml",
        "id: s.web--reads--s.db\nfrom: s.web\nto: s.db\nlabel: reads\n",
    ),
    (
        "relations/u--uses--s.web.yaml",
        "id: u--uses--s.web\nfrom: u\nto: s.web\nlabel: uses\n",
    ),
    (
        "views/v.yaml",
        "id: v\ntitle: V\ninclude: [\"parent = s\"]\n",
    ),
    (
        "views/people.yaml",
        "id: people\ntitle: People\ninclude: [\"kind = person\"]\n",
    ),
];

fn write(root: &Path, files: &[(String, String)]) {
    for (path, text) in files {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, text).unwrap();
    }
}

fn workspace() -> Workspace {
    let dir = tempfile::tempdir().unwrap();
    let files: Vec<(String, String)> = FILES
        .iter()
        .map(|(p, t)| ((*p).to_owned(), (*t).to_owned()))
        .collect();
    write(dir.path(), &files);
    let (ws, findings) = load::load(dir.path()).unwrap();
    assert!(findings.is_empty(), "{findings:?}");
    ws
}

fn ids(answer: &Answer) -> Vec<&str> {
    answer.found.iter().map(|e| e.id.as_str()).collect()
}

#[test]
fn query_answers_depends_on_used_by_and_impact() {
    let ws = workspace();
    let ask = |q, id| agent::query(&ws, q, id).unwrap();
    assert_eq!(ids(&ask(Question::DependsOn, "u")), ["s.db", "s.web"]);
    assert_eq!(ask(Question::DependsOn, "s.db").found.len(), 0);
    assert_eq!(ids(&ask(Question::UsedBy, "s.db")), ["s.web", "u"]);
    assert_eq!(ids(&ask(Question::UsedBy, "s.web")), ["u"]);
    // impact counts the children too, and never the subtree itself
    assert_eq!(ids(&ask(Question::Impact, "s")), ["u"]);
    assert_eq!(ids(&ask(Question::Impact, "s.db")), ["s.web", "u"]);
    let answer = ask(Question::UsedBy, "s.web");
    assert_eq!(answer.to_json()["question"], "used-by");
    assert_eq!(answer.to_json()["found"][0]["id"], "u");
    let text = answer.to_text();
    assert!(
        text.starts_with("s.web used-by: 1 element(s)\n  u (person, User)"),
        "{text}"
    );
}

#[test]
fn query_of_an_unknown_id_lists_known_ones() {
    let err = agent::query(&workspace(), Question::Impact, "nope").unwrap_err();
    assert!(
        err.contains("no element `nope`") && err.contains("s.web"),
        "{err}"
    );
}

#[test]
fn summary_lists_members_and_relations_and_refuses_unknown_views() {
    let ws = workspace();
    let text = agent::summary(&ws, "v").unwrap();
    assert!(
        text.starts_with("View v \"V\": 2 elements, 1 relations\n"),
        "{text}"
    );
    assert!(text.contains("s.web (container, Rust): Web in s"), "{text}");
    assert!(text.contains("s.web -> s.db: reads"), "{text}");
    let err = agent::summary(&ws, "nope").unwrap_err().to_string();
    assert!(err.contains("people, v"), "{err}");
}

#[test]
fn cli_agent_help_states_the_contract() {
    let out = atlas(&["agent-help"]);
    assert!(out.status.success());
    let text = String::from_utf8_lossy(&out.stdout);
    for needle in [
        "Commands",
        "query QUESTION ID",
        "Exit codes",
        "JSON contract",
        "schema_version",
        "--json",
    ] {
        assert!(
            text.contains(needle),
            "agent-help lacks `{needle}`:\n{text}"
        );
    }
}

#[test]
fn cli_query_and_summary() {
    let lib = sample("library");
    let lib = lib.to_str().unwrap();
    let out = atlas(&["query", "used-by", "lib.catalog", lib, "--json"]);
    assert!(out.status.success());
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["id"], "lib.catalog");
    assert_eq!(json["schema_version"], 1);
    assert!(
        json["found"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["id"] == "lib.api")
    );
    let text = atlas(&["query", "impact", "lib.catalog", lib]);
    assert!(String::from_utf8_lossy(&text.stdout).starts_with("lib.catalog impact: "));
    let bad = atlas(&["query", "depends-on", "nope", lib]);
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("no element `nope`"));
    let sum = atlas(&["summary", "lib-containers", lib]);
    assert!(String::from_utf8_lossy(&sum.stdout).starts_with("View lib-containers "));
    assert!(!atlas(&["summary", "nope", lib]).status.success());
}

/// `git` with the hook environment removed: under a commit hook `GIT_DIR` is set, and the scratch repo must not see it.
fn clean_git() -> Command {
    let mut cmd = Command::new("git");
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
    cmd
}

fn git(dir: &Path, args: &[&str]) {
    let out = clean_git()
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn prefixed(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files
        .iter()
        .map(|(p, t)| (format!("docs/atlas/{p}"), (*t).to_owned()))
        .collect()
}

/// A repo with the model in `docs/atlas`: tag `old` holds `FILES`; tag `new` adds a cache and changes the web tech.
fn repo_with_two_revisions() -> tempfile::TempDir {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q"]);
    write(repo.path(), &prefixed(&FILES));
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "old"]);
    git(repo.path(), &["tag", "old"]);
    write(
        repo.path(),
        &prefixed(&[
            (
                "elements/s.web.yaml",
                "id: s.web\nkind: container\nname: Web\nparent: s\ntech: Go\n",
            ),
            (
                "elements/s.cache.yaml",
                "id: s.cache\nkind: store\nname: Cache\nparent: s\n",
            ),
            (
                "relations/s.web--reads--s.cache.yaml",
                "id: s.web--reads--s.cache\nfrom: s.web\nto: s.cache\nlabel: reads\n",
            ),
        ]),
    );
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "new"]);
    git(repo.path(), &["tag", "new"]);
    repo
}

#[test]
fn diff_lists_added_changed_and_removed_and_the_changed_views() {
    let repo = repo_with_two_revisions();
    let dir = repo.path().join("docs/atlas");
    let old = diff::load_rev(&dir, "old").unwrap();
    let new = diff::load_rev(&dir, "new").unwrap();
    let d = diff::diff(&old, &new);
    assert_eq!(d.elements.added, ["s.cache"]);
    assert_eq!(d.elements.changed.len(), 1);
    assert_eq!(d.elements.changed[0].id, "s.web");
    assert_eq!(d.elements.changed[0].fields, ["tech"]);
    assert_eq!(d.relations.added, ["s.web--reads--s.cache"]);
    assert!(d.elements.removed.is_empty() && d.views.is_empty());
    assert_eq!(d.changed_views, ["v"], "the people view did not change");
    let back = diff::diff(&new, &old);
    assert_eq!(back.elements.removed, ["s.cache"]);
    assert_eq!(back.relations.removed, ["s.web--reads--s.cache"]);
    assert!(diff::diff(&old, &old).is_empty());
}

#[test]
fn diff_names_a_change_in_any_field() {
    let model = |element: &str, relation: &str, view: &str| {
        let files = [
            ("atlas.yaml", "format: atlas/0\nworkspace: t\n".to_owned()),
            (
                "elements/a.yaml",
                format!("id: a\nkind: component\nname: A\n{element}"),
            ),
            (
                "elements/b.yaml",
                "id: b\nkind: component\nname: B\n".to_owned(),
            ),
            (
                "relations/a--then--b.yaml",
                format!("id: a--then--b\nfrom: a\nto: b\n{relation}"),
            ),
            (
                "views/v.yaml",
                format!("id: v\ntitle: V\ninclude: [\"kind = component\"]\n{view}"),
            ),
        ]
        .map(|(path, text)| (path.to_owned(), text));
        evocaslab_atlas::load::load_texts(&files).unwrap().0
    };
    let old = model("", "", "");
    let new = model(
        "lane: one\npaths: [src]\nlabels: {uk: \"А\"}\n",
        "guard: ready\ncolor: \"#112233\"\n",
        "style: flow\nlegend: true\n",
    );
    let d = diff::diff(&old, &new);
    let fields = |delta: &diff::Delta| delta.changed.first().map(|c| c.fields.clone());
    assert_eq!(
        fields(&d.elements),
        Some(vec!["labels", "lane", "paths"]),
        "{d:?}"
    );
    assert_eq!(fields(&d.relations), Some(vec!["guard", "color"]), "{d:?}");
    assert_eq!(fields(&d.views), Some(vec!["style", "legend"]), "{d:?}");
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
    assert!(
        got == want,
        "{name} changed; rerun with UPDATE_GOLDEN=1 and read the diff"
    );
}

#[test]
fn diff_text_and_changed_view_svg_match_the_golden_files() {
    let repo = repo_with_two_revisions();
    let dir = repo.path().join("docs/atlas");
    let old = diff::load_rev(&dir, "old").unwrap();
    let new = diff::load_rev(&dir, "new").unwrap();
    let d = diff::diff(&old, &new);
    assert_golden("diff-old-new.txt", &d.to_text("old", "new"));
    let out_dir = repo.path().join("svg");
    let written = diff::render_views(&new, &d.changed_views, &out_dir).unwrap();
    assert_eq!(written.len(), 1);
    // Under fixtures/: the SVG and whitespace hooks skip that folder, so the file stays byte for byte.
    assert_golden(
        "../fixtures/golden-diff-view-v.svg",
        &fs::read_to_string(&written[0]).unwrap(),
    );
}

#[test]
fn cli_diff_prints_json_and_renders_only_changed_views() {
    let repo = repo_with_two_revisions();
    let dir = repo.path().join("docs/atlas");
    let dir = dir.to_str().unwrap();
    let out_dir = repo.path().join("svg");
    let out = atlas(&[
        "diff",
        "old",
        "new",
        dir,
        "--render",
        out_dir.to_str().unwrap(),
    ]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(
        text.contains("elements: +1 -0 ~1") && text.contains("  ~ s.web: tech"),
        "{text}"
    );
    assert!(text.contains("changed views: v"), "{text}");
    assert!(
        fs::read_to_string(out_dir.join("v.svg"))
            .unwrap()
            .contains("<svg")
    );
    assert!(!out_dir.join("people.svg").exists());
    let json = atlas(&["diff", "old", "new", dir, "--json"]);
    let json: serde_json::Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(json["elements"]["added"][0], "s.cache");
    assert_eq!(json["changed_views"][0], "v");
    assert_eq!(json["schema_version"], 1);
    let same = atlas(&["diff", "new", "new", dir]);
    assert!(String::from_utf8_lossy(&same.stdout).contains("no change"));
    let bad = atlas(&["diff", "old", "nope", dir]);
    assert!(!bad.status.success());
    assert!(String::from_utf8_lossy(&bad.stderr).contains("`nope` is not a commit"));
}

#[test]
fn diff_load_rev_fails_on_invalid_yaml() {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q"]);
    let dir = repo.path().join("docs/atlas");
    fs::create_dir_all(dir.join("elements")).unwrap();
    fs::write(dir.join("atlas.yaml"), "format: atlas/0\nworkspace: t\n").unwrap();
    fs::write(dir.join("elements/s.yaml"), "id: [\n").unwrap();
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "broken"]);
    git(repo.path(), &["tag", "broken"]);

    let err = diff::load_rev(&dir, "broken").unwrap_err();
    assert!(err.starts_with("at `broken`: "), "{err}");
}

#[test]
fn help_example_that_writes_an_svg_asks_for_svg() {
    let out = atlas(&["--help"]);
    let text = String::from_utf8_lossy(&out.stdout);
    let examples: Vec<&str> = text.lines().filter(|l| l.contains(".svg")).collect();
    assert!(!examples.is_empty(), "{text}");
    assert!(
        examples.iter().all(|l| l.contains("--format svg")),
        "{examples:?}"
    );
}

#[test]
fn diff_load_rev_fails_when_revision_lacks_workspace() {
    let repo = tempfile::tempdir().unwrap();
    git(repo.path(), &["init", "-q"]);
    fs::write(repo.path().join("README.md"), "hello\n").unwrap();
    git(repo.path(), &["add", "-A"]);
    git(repo.path(), &["commit", "-q", "-m", "empty"]);
    git(repo.path(), &["tag", "empty"]);

    let dir = repo.path().join("docs/atlas");
    fs::create_dir_all(&dir).unwrap();
    let err = diff::load_rev(&dir, "empty").unwrap_err();
    assert!(
        err.contains("has no atlas workspace at revision `empty`"),
        "{err}"
    );
}

/// Two contexts: `core` owns `src` and `scripts/*.py`, `web` owns `src/web` and the crate `crates/web-core`;
/// `web` is downstream of `core`.
const CONTEXT_FILES: [(&str, &str); 5] = [
    ("atlas.yaml", "format: atlas/0\nworkspace: ctx\n"),
    (
        "elements/core.yaml",
        "id: core\nkind: system\nname: Core\ntags: [context]\nsources:\n  - {kind: folder, ref: src}\npaths: [src, scripts/*.py]\nglossary:\n  - {term: item, meaning: a thing}\nlinks:\n  - {kind: practice, ref: practices/core.md}\n",
    ),
    (
        "elements/web.yaml",
        "id: web\nkind: system\nname: Web\ntags: [context]\nsources:\n  - {kind: crate, ref: web-core}\n  - {kind: table, ref: users}\npaths: [src/web/]\n",
    ),
    (
        "elements/loose.yaml",
        "id: loose\nkind: system\nname: Loose\n",
    ),
    (
        "relations/web--uses--core.yaml",
        "id: web--uses--core\nfrom: web\nto: core\npattern: customer-supplier\n",
    ),
];

fn context_files() -> Vec<(String, String)> {
    CONTEXT_FILES
        .iter()
        .map(|(p, t)| ((*p).to_owned(), (*t).to_owned()))
        .collect()
}

fn load_files(files: &[(String, String)]) -> Workspace {
    let dir = tempfile::tempdir().unwrap();
    write(dir.path(), files);
    load::load(dir.path()).unwrap().0
}

#[test]
fn where_takes_the_longest_prefix_and_names_relations_words_and_links() {
    let ws = load_files(&context_files());
    let owner = agent::locate(&ws, "src/web/page.rs").owner.unwrap();
    assert_eq!(
        (owner.id.as_str(), owner.matched.as_str()),
        ("web", "src/web")
    );
    assert_eq!(owner.relations, ["-> core (customer-supplier)"]);
    let top = agent::locate(&ws, "./src/lib.rs");
    assert_eq!(top.path, "src/lib.rs");
    let owner = top.owner.unwrap();
    assert_eq!(owner.id, "core");
    assert_eq!(owner.terms, ["item"]);
    assert_eq!(owner.links, ["practice:practices/core.md"]);
    assert_eq!(owner.relations, ["<- web (customer-supplier)"]);
    let text = agent::locate(&ws, "src/lib.rs").to_text();
    assert!(
        text.starts_with("src/lib.rs: owned by core (Core), via src\n"),
        "{text}"
    );
    assert!(text.len() < 400, "{text}");
}

#[test]
fn where_reads_globs_and_crate_sources() {
    let ws = load_files(&context_files());
    let id = |p: &str| agent::locate(&ws, p).owner.map(|o| o.id);
    assert_eq!(id("scripts/tool.py").as_deref(), Some("core"));
    assert_eq!(id("scripts/tool.sh"), None);
    assert_eq!(id("crates/web-core/src/lib.rs").as_deref(), Some("web"));
    assert_eq!(id("crates/web-core").as_deref(), Some("web"));
    assert_eq!(id("src/webby.rs").as_deref(), Some("core"));
}

#[test]
fn where_of_an_unowned_path_is_an_answer_not_an_error() {
    let ws = load_files(&context_files());
    let located = agent::locate(&ws, "docs/readme.md");
    assert!(located.owner.is_none());
    assert!(located.to_text().contains("unowned"));
    assert!(located.to_json()["owner"].is_null());
}

#[test]
fn where_caps_a_long_list_and_list_names_the_contexts() {
    let mut files = context_files();
    for i in 0..9 {
        files.push((
            format!("relations/web--r{i}--core.yaml"),
            format!("id: web--r{i}--core\nfrom: web\nto: core\n"),
        ));
    }
    let ws = load_files(&files);
    let text = agent::locate(&ws, "src/web/a.rs").to_text();
    assert!(text.contains("+4 more"), "{text}");
    let list = agent::list(&ws);
    assert!(list.starts_with("2 context(s)\n"), "{list}");
    assert!(list.contains("core (Core): 2 path(s)"), "{list}");
}

#[test]
fn owned_share_counts_files_a_context_claims() {
    let ws = load_files(&context_files());
    let files: Vec<String> = ["src/a.rs", "src/web/b.rs", "scripts/x.py", "other/y.rs"]
        .iter()
        .map(|f| (*f).to_owned())
        .collect();
    assert_eq!(agent::owned_share(&ws, &files), (3, 4));
}

#[test]
fn summary_prints_the_paths_of_each_context() {
    let mut files = context_files();
    files.push((
        "views/all.yaml".to_owned(),
        "id: all\ntitle: All\ninclude: [\"kind = system\"]\n".to_owned(),
    ));
    let text = agent::summary(&load_files(&files), "all").unwrap();
    assert!(text.contains("    paths: src, scripts/*.py"), "{text}");
}

#[test]
fn cli_where_and_the_owned_share_of_check() {
    let repo = tempfile::tempdir().unwrap();
    let mut files: Vec<(String, String)> = context_files()
        .into_iter()
        .map(|(p, t)| (format!("docs/atlas/{p}"), t))
        .collect();
    // One owned and three unowned code files: 25 %, below the 92 % minimum.
    for f in ["src/a.rs", "x/b.rs", "y/c.py", "z/d.sh"] {
        files.push((f.to_owned(), String::new()));
    }
    write(repo.path(), &files);
    git(repo.path(), &["init", "-q"]);
    git(repo.path(), &["add", "-A"]);
    let ws = repo.path().join("docs/atlas");
    let dir = ws.to_str().unwrap();
    let out = atlas(&["query", "where", "src/web/a.rs", dir, "--json"]);
    assert!(out.status.success());
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["owner"]["id"], "web");
    assert_eq!(json["schema_version"], 1);
    let none = atlas(&["query", "where", "nowhere/a.rs", dir]);
    assert!(none.status.success());
    assert!(String::from_utf8_lossy(&none.stdout).contains("unowned"));
    let low = atlas(&["check", dir]);
    assert!(!low.status.success());
    let stderr = String::from_utf8_lossy(&low.stderr);
    assert!(
        stderr.contains("25 % of the 4 tracked code files"),
        "{stderr}"
    );
    assert!(String::from_utf8_lossy(&low.stdout).contains("1 of 4 code files (25 %)"));
}
