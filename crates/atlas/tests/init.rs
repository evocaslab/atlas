//! Tests of `atlas init` (a drafted first model) and `atlas check` (the one-command drift hook), on a tiny invented
//! repo built in a temp dir.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use rstest::rstest;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use evocaslab_atlas::init;
use evocaslab_atlas::load;

fn atlas(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_evocaslab-atlas"))
        .args(args)
        .output()
        .unwrap()
}

fn text(out: &[u8]) -> String {
    String::from_utf8_lossy(out).into_owned()
}

fn write(root: &Path, files: &[(&str, &str)]) {
    for (path, body) in files {
        let full = root.join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, body).unwrap();
    }
}

/// A Rust workspace (a binary with routes, a library), a compose file and a SQL migration. Invented names.
fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\n    \"crates/*\",\n]\nresolver = \"3\"\n",
            ),
            (
                "crates/shopfront/Cargo.toml",
                "[package]\nname = \"shopfront\"\n\n[dependencies]\npricing = { path = \"../pricing\" }\nserde = \"1\"\n",
            ),
            (
                "crates/shopfront/src/main.rs",
                "fn main() {\n    let r = Router::new().route(\"/cart\", get(c)).route(\"/health\", get(h));\n}\n",
            ),
            (
                "crates/pricing/Cargo.toml",
                "[package]\nname = \"pricing\"\n",
            ),
            ("crates/pricing/src/lib.rs", "pub fn price() {}\n"),
            (
                "docker-compose.yml",
                "services:\n  web:\n    build: .\n    depends_on:\n      - cache\n      - ledger\n  ledger:\n    image: postgres:16\n  cache:\n    image: redis:7\n    depends_on:\n      ledger:\n        condition: service_started\n",
            ),
            (
                "migrations/001.sql",
                "CREATE TABLE IF NOT EXISTS orders (id int);\ncreate table \"carts\" (id int);\n",
            ),
        ],
    );
    dir
}

#[test]
fn the_draft_lists_crates_services_tables_and_their_links_sorted() {
    let dir = repo();
    let files = init::draft(dir.path(), "shop").unwrap();
    let names: Vec<&str> = files.iter().map(|(p, _)| p.as_str()).collect();
    let mut sorted = names.clone();
    sorted.sort_unstable();
    assert_eq!(names, sorted, "files come out sorted");
    for expected in [
        "atlas.yaml",
        "elements/shop.yaml",
        "elements/shop.shopfront.yaml",
        "elements/shop.pricing.yaml",
        "elements/shop.web.yaml",
        "elements/shop.ledger.yaml",
        "elements/shop.orders.yaml",
        "relations/shop.shopfront--depends-on--shop.pricing.yaml",
        "relations/shop.web--depends-on--shop.ledger.yaml",
        "relations/shop.cache--depends-on--shop.ledger.yaml",
        "views/overview.yaml",
    ] {
        assert!(names.contains(&expected), "{expected} missing in {names:?}");
    }
    let get = |n: &str| files.iter().find(|(p, _)| p == n).unwrap().1.clone();
    assert!(get("atlas.yaml").contains("draft: true"));
    let front = get("elements/shop.shopfront.yaml");
    assert!(
        front.contains("kind: container") && front.contains("/cart"),
        "{front}"
    );
    assert!(
        front.contains("kind: crate") && front.contains("crates/shopfront"),
        "{front}"
    );
    assert!(get("elements/shop.pricing.yaml").contains("kind: component"));
    assert!(get("elements/shop.ledger.yaml").contains("kind: store"));
    assert!(get("elements/shop.orders.yaml").contains("kind: table"));
    assert_eq!(
        files,
        init::draft(dir.path(), "shop").unwrap(),
        "deterministic"
    );
}

#[test]
fn sqlalchemy_tablenames_become_store_elements() {
    let dir = repo();
    write(
        dir.path(),
        &[
            (
                "app/models/user.py",
                "class User(Base):\n    __tablename__: str = \"users\"\n    id = 1\n\nclass Tag(Base):\n    __tablename__ = 'tags'\n",
            ),
            (
                "app/models/preset.py",
                "class Preset(Base):\n    __tablename__: str = table_name(\"reports\", \"presets\")\n    __table_args__: tuple[Index] = (\n        Index(\"ix\", \"a\"),\n    )\n\nclass Odd(Base):\n    __tablename__ = compute()\n",
            ),
            (
                "app/models/dup.py",
                "class Order(Base):\n    __tablename__ = \"orders\"\n",
            ),
            (
                "app/models/base.py",
                "class Named(Base):\n    __tablename__: str\n    kind = \"not-a-table\"\n",
            ),
            (".venv/lib/skipped.py", "__tablename__ = \"hidden\"\n"),
        ],
    );
    let files = init::draft(dir.path(), "shop").unwrap();
    assert!(!files.iter().any(|(p, _)| p.contains("not-a-table")));
    let get = |n: &str| files.iter().find(|(p, _)| p == n).map(|f| f.1.clone());
    for (id, table) in [
        ("shop.users", "users"),
        ("shop.tags", "tags"),
        ("shop.reports-presets", "reports_presets"),
    ] {
        let el = get(&format!("elements/{id}.yaml")).unwrap_or_else(|| panic!("{id} missing"));
        assert!(
            el.contains("kind: store") && el.contains("SQLAlchemy table"),
            "{el}"
        );
        assert!(el.contains("kind: table") && el.contains(table), "{el}");
        assert!(
            el.contains("kind: file") && el.contains("app/models/"),
            "{el}"
        );
    }
    assert!(
        get("elements/shop.orders.yaml").is_some() && get("elements/shop.orders-2.yaml").is_none(),
        "a table in SQL and in a model is one element"
    );
    assert!(
        files.iter().all(|(p, _)| !p.contains("hidden")),
        "hidden folders are skipped"
    );
    assert!(
        files.iter().all(|(p, _)| !p.contains("odd")),
        "computed names are not guessed"
    );
}

#[test]
fn a_drafted_workspace_validates_with_a_note_and_its_tags_resolve() {
    let repo = repo();
    let root = repo.path().to_str().unwrap();
    let init = atlas(&["init", root]);
    assert!(init.status.success(), "{}", text(&init.stderr));
    let ws = repo.path().join("docs/atlas");
    let w = ws.to_str().unwrap();
    let v = atlas(&["validate", w, "--strict"]);
    assert!(v.status.success(), "{}", text(&v.stderr));
    assert!(text(&v.stderr).contains("note: atlas.yaml") && text(&v.stderr).contains("draft"));
    let t = atlas(&["check-tags", w, "--strict", "--repo-root", root]);
    assert!(t.status.success(), "{}", text(&t.stderr));
    let r = atlas(&["render", "overview", w, "--format", "svg"]);
    assert!(r.status.success(), "{}", text(&r.stderr));
}

#[test]
fn init_refuses_to_overwrite_without_force() {
    let repo = repo();
    let root = repo.path().to_str().unwrap();
    assert!(atlas(&["init", root]).status.success());
    let marker = repo.path().join("docs/atlas/elements/mine.yaml");
    fs::write(&marker, "id: mine\nkind: system\nname: Mine\n").unwrap();
    let again = atlas(&["init", root]);
    assert_eq!(again.status.code(), Some(1));
    assert!(
        text(&again.stderr).contains("--force"),
        "{}",
        text(&again.stderr)
    );
    assert!(marker.exists());
    assert!(atlas(&["init", root, "--force"]).status.success());
    assert!(!marker.exists(), "--force rewrites the generated folders");
}

#[test]
fn init_on_a_folder_with_nothing_to_draft_fails() {
    let dir = tempfile::tempdir().unwrap();
    let out = atlas(&["init", dir.path().to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("nothing to draft"),
        "{}",
        text(&out.stderr)
    );
    assert!(!dir.path().join("docs/atlas").exists());
}

const CTX_A: &str = "id: ctx.a\nkind: system\nname: Alpha\ntags: [context]\nsources:\n  - {kind: folder, ref: a}\npaths: [a]\nglossary:\n  - {term: Cart, meaning: \"a basket\"}\n";
const CTX_B: &str = "id: ctx.b\nkind: system\nname: Beta\ntags: [context]\nsources:\n  - {kind: folder, ref: b}\npaths: [b]\nglossary:\n  - {term: Price, meaning: \"a cost\"}\n";

fn contexts_repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("a/caller.py", "import helper_beta\n"),
            ("b/helper_beta.py", "X = 1\n"),
            ("docs/atlas/atlas.yaml", "format: atlas/0\nworkspace: t\n"),
            ("docs/atlas/elements/ctx.a.yaml", CTX_A),
            ("docs/atlas/elements/ctx.b.yaml", CTX_B),
            (
                "docs/atlas/views/v.yaml",
                "id: v\ntitle: V\nstyle: context\ninclude: [\"tag = context\"]\n",
            ),
        ],
    );
    dir
}

#[test]
fn check_runs_validate_tags_and_drift_in_one_exit_code() {
    let repo = contexts_repo();
    let root = repo.path().to_str().unwrap();
    let ws = repo.path().join("docs/atlas");
    let w = ws.to_str().unwrap();
    let bad = atlas(&["check", w, "--repo-root", root]);
    assert_eq!(bad.status.code(), Some(1), "{}", text(&bad.stderr));
    assert!(
        text(&bad.stderr).contains("ctx.a -> ctx.b"),
        "{}",
        text(&bad.stderr)
    );
    assert!(
        text(&bad.stdout).contains("atlas check FAILED"),
        "{}",
        text(&bad.stdout)
    );
    write(
        &ws,
        &[(
            "relations/ctx.a--reads--ctx.b.yaml",
            "id: ctx.a--reads--ctx.b\nfrom: ctx.a\nto: ctx.b\nlabel: reads\npattern: conformist\n",
        )],
    );
    let ok = atlas(&["check", w, "--repo-root", root]);
    assert!(
        ok.status.success(),
        "{}{}",
        text(&ok.stdout),
        text(&ok.stderr)
    );
    assert!(text(&ok.stdout).contains("atlas check ok"));
}

#[test]
fn check_finds_the_repo_root_and_works_without_contexts() {
    let repo = repo();
    let root = repo.path().to_str().unwrap();
    assert!(atlas(&["init", root]).status.success());
    fs::create_dir_all(repo.path().join(".git")).unwrap();
    let ws = repo.path().join("docs/atlas");
    let out = atlas(&["check", ws.to_str().unwrap()]);
    assert!(
        out.status.success(),
        "{}{}",
        text(&out.stdout),
        text(&out.stderr)
    );
    let (w, _) = load::load(&ws).unwrap();
    assert!(w.manifest.value.draft);
}

/// Two crates, `b` depending on `a`, and a model drafted from them.
fn drafted_pair() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"crates/*\"]\n"),
            ("crates/a/Cargo.toml", "[package]\nname = \"a\"\n"),
            (
                "crates/b/Cargo.toml",
                "[package]\nname = \"b\"\n\n[dependencies]\na = { path = \"../a\" }\n",
            ),
        ],
    );
    let init = atlas(&["init", dir.path().to_str().unwrap()]);
    assert!(init.status.success(), "{}", text(&init.stderr));
    dir
}

fn check(repo: &Path, extra: &[&str]) -> Output {
    let ws = repo.join("docs/atlas");
    let mut args = vec![
        "check",
        ws.to_str().unwrap(),
        "--repo-root",
        repo.to_str().unwrap(),
    ];
    args.extend_from_slice(extra);
    atlas(&args)
}

#[test]
fn check_fails_on_a_removed_crate_dependency_and_reports_a_new_crate() {
    let dir = drafted_pair();
    let before = check(dir.path(), &["--strict"]);
    assert!(before.status.success(), "{}", text(&before.stderr));
    write(
        dir.path(),
        &[
            ("crates/b/Cargo.toml", "[package]\nname = \"b\"\n"),
            (
                "crates/c/Cargo.toml",
                "[package]\nname = \"c\"\n\n[dependencies]\na = { path = \"../a\" }\n",
            ),
        ],
    );
    let after = check(dir.path(), &[]);
    let said = text(&after.stderr);
    assert_eq!(after.status.code(), Some(1), "{said}");
    assert!(said.contains("has no Cargo dependency"), "{said}");
    assert!(said.contains("crate `crates/c` has no element"), "{said}");
}

#[rstest]
#[case::dev_dependencies(
    "[package]\nname = \"b\"\n\n[dev-dependencies]\na = { path = \"../a\" }\n"
)]
#[case::build_dependencies_table(
    "[package]\nname = \"b\"\n\n[build-dependencies.a]\npath = \"../a\"\n"
)]
#[case::target_dependencies_dotted_key(
    "[package]\nname = \"b\"\n\n[target.'cfg(unix)'.dependencies]\na.path = \"../a\"\n"
)]
#[case::renamed_inline(
    "[package]\nname = \"b\"\n\n[dependencies]\nrenamed = { package = \"a\", path = \"../a\" }\n"
)]
#[case::renamed_table(
    "[package]\nname = \"b\"\n\n[dependencies.renamed]\npackage = \"a\"\npath = \"../a\"\n"
)]
#[case::from_the_workspace("[package]\nname = \"b\"\n\n[dependencies]\nshort.workspace = true\n")]
fn a_dependency_declared_any_cargo_way_is_not_stale(#[case] manifest: &str) {
    let dir = drafted_pair();
    write(
        dir.path(),
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"crates/*\"]\n\n[workspace.dependencies]\nshort = { package = \"a\", path = \"crates/a\" }\n",
            ),
            ("crates/b/Cargo.toml", manifest),
        ],
    );
    let out = check(dir.path(), &["--strict"]);
    assert!(out.status.success(), "{manifest}\n{}", text(&out.stderr));
}

/// Add a source to the drafted element whose file ends in `suffix`.
fn add_source(repo: &Path, suffix: &str, source: &str) {
    let path = fs::read_dir(repo.join("docs/atlas/elements"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_str().unwrap().ends_with(suffix))
        .unwrap();
    let body = fs::read_to_string(&path).unwrap();
    let body = body.replace("sources:\n", &format!("sources:\n  - {source}\n"));
    fs::write(path, body).unwrap();
}

#[rstest]
#[case::renamed_inline_with_another_path(
    PLAIN_A,
    "[package]\nname = \"b\"\n\n[dependencies]\nx = { path = \"../../packages/a\", package = \"a\" }\n"
)]
#[case::renamed_dotted_keys(
    PLAIN_A,
    "[package]\nname = \"b\"\n\n[dependencies]\nshort.package = \"a\"\nshort.path = \"../a\"\n"
)]
#[case::target_name_with_a_comment("[package]\nname = \"a\" # the library\n", B_ON_A)]
#[case::target_name_in_single_quotes("[package]\nname = 'a'\n", B_ON_A)]
fn any_toml_spelling_of_a_dependency_is_not_stale(#[case] target: &str, #[case] manifest: &str) {
    let dir = drafted_pair();
    write(
        dir.path(),
        &[
            ("crates/a/Cargo.toml", target),
            ("crates/b/Cargo.toml", manifest),
        ],
    );
    let out = check(dir.path(), &["--strict"]);
    assert!(
        out.status.success(),
        "{target}{manifest}\n{}",
        text(&out.stderr)
    );
}

const PLAIN_A: &str = "[package]\nname = \"a\"\n";
const B_ON_A: &str = "[package]\nname = \"b\"\n\n[dependencies]\na = { path = \"../a\" }\n";

#[test]
fn elements_that_share_a_crate_or_are_compose_services_need_no_cargo_dependency() {
    let dir = drafted_pair();
    write(
        dir.path(),
        &[("crates/b/Cargo.toml", "[package]\nname = \"b\"\n")],
    );
    add_source(dir.path(), ".b.yaml", "{kind: crate, ref: \"crates/a\"}");
    let out = check(dir.path(), &["--strict"]);
    assert!(out.status.success(), "shared: {}", text(&out.stderr));

    let dir = drafted_pair();
    write(
        dir.path(),
        &[
            ("crates/b/Cargo.toml", "[package]\nname = \"b\"\n"),
            (
                "compose.yaml",
                "services:\n  a:\n    image: x\n  b:\n    image: y\n    depends_on: [a]\n",
            ),
        ],
    );
    add_source(dir.path(), ".a.yaml", "{kind: compose-service, ref: a}");
    add_source(dir.path(), ".b.yaml", "{kind: compose-service, ref: b}");
    let out = check(dir.path(), &["--strict"]);
    assert!(out.status.success(), "compose: {}", text(&out.stderr));
}

#[test]
fn a_dotted_ref_covers_its_crate_and_an_excluded_member_is_not_covered() {
    let dir = drafted_pair();
    let element = fs::read_dir(dir.path().join("docs/atlas/elements"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.to_str().unwrap().ends_with(".a.yaml"))
        .unwrap();
    let body = fs::read_to_string(&element).unwrap();
    assert!(body.contains("\"crates/a\""), "{body}");
    fs::write(&element, body.replace("\"crates/a\"", "\"./crates/a/\"")).unwrap();
    write(
        dir.path(),
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"crates/*\"]\nexclude = [\"crates/scratch\"]\n",
            ),
            (
                "crates/scratch/Cargo.toml",
                "[package]\nname = \"scratch\"\n",
            ),
        ],
    );
    let out = check(dir.path(), &["--strict"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
}

#[test]
fn a_crate_outside_crates_is_covered_and_its_absence_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("Cargo.toml", "[workspace]\nmembers = [\"tools/one\"]\n"),
            ("tools/one/Cargo.toml", "[package]\nname = \"one\"\n"),
        ],
    );
    let init = atlas(&["init", dir.path().to_str().unwrap()]);
    assert!(init.status.success(), "{}", text(&init.stderr));
    assert!(check(dir.path(), &["--strict"]).status.success());
    write(
        dir.path(),
        &[
            (
                "Cargo.toml",
                "[workspace]\nmembers = [\"tools/one\", \"tools/two\"]\n",
            ),
            ("tools/two/Cargo.toml", "[package]\nname = \"two\"\n"),
        ],
    );
    let out = check(dir.path(), &["--strict"]);
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("crate `tools/two` has no element"), "{said}");
}

#[rstest]
#[case::invalid_yaml("services:\n  web: [\n")]
#[case::wrong_shape("services:\n  - web\n")]
fn init_fails_on_an_unparsable_compose_file(#[case] compose: &str) {
    let dir = repo();
    write(dir.path(), &[("docker-compose.yml", compose)]);
    let err = init::draft(dir.path(), "shop").unwrap_err();
    assert!(err.contains("docker-compose.yml"), "{err}");
    assert!(err.contains("yaml:"), "{err}");
    let out = atlas(&["init", dir.path().to_str().unwrap()]);
    let said = text(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{said}");
    assert!(said.contains("docker-compose.yml"), "{said}");
    assert!(!dir.path().join("docs/atlas").exists());
}

#[test]
fn init_fails_on_a_non_utf8_compose_file() {
    let dir = repo();
    fs::write(dir.path().join("docker-compose.yml"), b"\xff\xfe").unwrap();
    let err = init::draft(dir.path(), "shop").unwrap_err();
    assert!(err.contains("docker-compose.yml"), "{err}");
    assert!(!err.contains("nothing to draft"), "{err}");
}

#[test]
fn init_on_a_file_is_a_bad_input_not_an_empty_repo() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("Cargo.toml");
    fs::write(&file, "[package]\nname = \"shop\"\n").unwrap();
    let out = atlas(&["init", file.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
}

#[test]
fn walk_refuses_a_workspace_with_a_file_it_cannot_parse() {
    let dir = tempfile::tempdir().unwrap();
    write(
        dir.path(),
        &[
            ("atlas.yaml", "format: atlas/0\nworkspace: w\ntitle: W\n"),
            ("elements/broken.yaml", "id: [\n"),
        ],
    );
    let out = atlas(&["walk", "flow", dir.path().to_str().unwrap()]);
    assert_ne!(out.status.code(), Some(0));
    assert!(
        text(&out.stderr).contains("broken.yaml"),
        "{}",
        text(&out.stderr)
    );
}
