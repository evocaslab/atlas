//! Drift between a context model and the code: `atlas query drift` lists cross-context references found in the code
//! that no relation declares.
//!
//! A context owns the files and folders in its `paths:` (and the `crate` sources it carries). Two kinds of reference
//! are read:
//!
//! - a Cargo dependency from a crate of one context on a crate of another (`[dependencies]` and
//!   `[target.*.dependencies]` of its `Cargo.toml`, under the real package name; dev and build ones do not count);
//! - a file of one context that names a code file (`.py`, `.rs`, `.sh`) of another by its unique base name behind a
//!   `/` or a quote (a path join, `include_str!`, `spec_from_file_location`), or that `import`s/`from`-imports a Python
//!   module of another by its stem.
//!
//! A coupling `A -> B` is declared when a relation `A --> B` exists (the other way too for the symmetric patterns).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::context;
use crate::load::{Code, Finding, Workspace};
use crate::model::SourceKind;
use crate::tags::glob_match;

/// Directories the walk never enters.
const SKIP_DIRS: [&str; 8] = [
    ".git",
    "target",
    "node_modules",
    "repos",
    "worktrees",
    ".claude",
    ".venv",
    "vendor",
];

/// Base names too generic to say anything.
const GENERIC: [&str; 8] = [
    "main.rs",
    "lib.rs",
    "mod.rs",
    "__init__.py",
    "conftest.py",
    "build.rs",
    "tests.rs",
    "__main__.py",
];

/// One cross-context coupling found in the code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coupling {
    /// The context that refers (downstream).
    pub from: String,
    /// The context referred to (upstream).
    pub to: String,
    /// `file:line` places, sorted, first ones only.
    pub evidence: Vec<String>,
    /// How many places in all.
    pub total: usize,
    /// Whether a relation declares it.
    pub declared: bool,
}

/// All couplings found, declared or not, sorted by `(from, to)`.
#[must_use]
pub fn scan(ws: &Workspace, root: &Path) -> Vec<Coupling> {
    let ctxs = context::contexts(ws);
    let ids: Vec<&str> = ctxs.iter().map(|c| c.value.id.as_str()).collect();
    // Owned files: relative path -> (literal length of the claiming pattern, context index). The longest claim wins,
    // as in `agent::locate`; a tie goes to the first context.
    let mut claims: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    for (i, c) in ctxs.iter().enumerate() {
        for p in &c.value.paths {
            let len = p
                .trim_end_matches('/')
                .chars()
                .filter(|c| *c != '*')
                .count();
            for f in expand(root, p) {
                let claim = claims.entry(f).or_insert((len, i));
                if len > claim.0 {
                    *claim = (len, i);
                }
            }
        }
    }
    let owner: BTreeMap<String, usize> = claims.into_iter().map(|(f, (_, i))| (f, i)).collect();
    let mut found: BTreeMap<(usize, usize), Vec<String>> = BTreeMap::new();
    crate_edges(ws, root, &mut found);
    file_refs(root, &owner, &mut found);
    let mut out: Vec<Coupling> = found
        .into_iter()
        .filter(|((a, b), _)| a != b)
        .map(|((a, b), mut ev)| {
            ev.sort();
            ev.dedup();
            let total = ev.len();
            ev.truncate(4);
            let (from, to) = (ids[a], ids[b]);
            Coupling {
                from: from.to_owned(),
                to: to.to_owned(),
                evidence: ev,
                total,
                declared: declared(ws, from, to),
            }
        })
        .collect();
    out.sort_by(|a, b| (&a.from, &a.to).cmp(&(&b.from, &b.to)));
    out
}

fn declared(ws: &Workspace, from: &str, to: &str) -> bool {
    ws.relations.iter().any(|r| {
        let v = &r.value;
        (v.from == from && v.to == to)
            || (v.from == to
                && v.to == from
                && v.pattern.is_some_and(crate::model::Pattern::is_symmetric))
    })
}

fn parent_dir(path: &str) -> &str {
    path.rfind('/').and_then(|i| path.get(..i)).unwrap_or("")
}

/// The folder a `paths:` entry starts in: the entry itself, or the folder before its first `*`.
#[must_use]
pub fn base_dir(pat: &str) -> &str {
    match pat.find('*') {
        Some(star) => parent_dir(pat.get(..star).unwrap_or("")),
        None => pat,
    }
}

/// Files under a `paths:` entry, relative to the root with `/` separators.
pub(crate) fn expand(root: &Path, pattern: &str) -> Vec<String> {
    // Collected paths never start with `./`.
    let pat = pattern.trim_start_matches("./").trim_end_matches('/');
    let base = if pat.contains('*') || root.join(pat).is_dir() {
        base_dir(pat)
    } else {
        parent_dir(pat)
    };
    let mut files = Vec::new();
    walk(root, &root.join(base), &mut files);
    let deep = format!("{pat}/*");
    files.retain(|f| f == pat || glob_match(pat, f) || glob_match(&deep, f));
    files
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(read) = fs::read_dir(dir) else {
        if dir.is_file() {
            push_rel(root, dir, out);
        }
        return;
    };
    let mut paths: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for p in paths {
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if p.is_dir() {
            if !SKIP_DIRS.contains(&name) {
                walk(root, &p, out);
            }
        } else {
            push_rel(root, &p, out);
        }
    }
}

fn push_rel(root: &Path, file: &Path, out: &mut Vec<String>) {
    if let Ok(rel) = file.strip_prefix(root) {
        out.push(rel.to_string_lossy().replace('\\', "/"));
    }
}

/// The `[package] name` of a `Cargo.toml`, however TOML spells it.
pub(crate) fn package_name(text: &str) -> Option<String> {
    let manifest: toml::Table = text.parse().ok()?;
    manifest
        .get("package")?
        .get("name")?
        .as_str()
        .map(str::to_owned)
}

/// Whether a table header's inner text is a normal dependency table (`dependencies`, or a target's).
fn is_dependency_table(name: &str) -> bool {
    name == "dependencies" || name.starts_with("target.") && name.ends_with(".dependencies")
}

/// The package each normal or target dependency key of a manifest stands for: its `package` (here, or in `renames`,
/// the workspace's own, when inherited), else the key itself.
fn packages_by_key(text: &str, renames: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let Ok(manifest) = text.parse::<toml::Table>() else {
        return BTreeMap::new();
    };
    let targets = manifest
        .get("target")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(|all| all.values().filter_map(toml::Value::as_table));
    std::iter::once(&manifest)
        .chain(targets)
        .filter_map(|table| table.get("dependencies")?.as_table())
        .flatten()
        .map(|(key, entry)| (key.clone(), crate::tags::package_named(key, entry, renames)))
        .collect()
}

/// `[(package depended on, line)]` of a `Cargo.toml`: its `[dependencies]` and `[target.*.dependencies]`.
pub(crate) fn cargo_deps(text: &str, renames: &BTreeMap<String, String>) -> Vec<(String, usize)> {
    let packages = packages_by_key(text, renames);
    let mut in_table = false;
    let mut deps = Vec::new();
    let mut push = |key: &str, line: usize| {
        if let Some(package) = packages.get(key.trim().trim_matches(['"', '\''])) {
            deps.push((package.clone(), line));
        }
    };
    for (i, line) in text.lines().enumerate() {
        let t = line.trim();
        if t.starts_with('[') {
            // A comment may follow the header.
            let header = t.split('#').next().unwrap_or(t).trim_end();
            let name = header.trim_start_matches('[').trim_end_matches(']');
            in_table = is_dependency_table(name);
            if let Some((table, key)) = name.rsplit_once('.')
                && is_dependency_table(table)
            {
                push(key, i + 1);
            }
        } else if in_table && let Some((key, _)) = t.split_once('=') {
            push(key.split('.').next().unwrap_or(key), i + 1);
        }
    }
    deps
}

/// `root` joined with the model-given relative path `rel`, or `None` when `rel` could leave `root`: an absolute path,
/// a drive or root prefix, or a `..` component. The model is input, so its paths are not trusted.
pub(crate) fn inside(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = Path::new(rel);
    rel.components()
        .all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        })
        .then(|| root.join(rel))
}

fn crate_edges(ws: &Workspace, root: &Path, found: &mut BTreeMap<(usize, usize), Vec<String>>) {
    let ctxs = context::contexts(ws);
    let mut by_package: BTreeMap<String, usize> = BTreeMap::new();
    let mut manifests: Vec<(usize, String, String)> = Vec::new();
    for (i, c) in ctxs.iter().enumerate() {
        for s in c
            .value
            .sources
            .iter()
            .filter(|s| s.kind == SourceKind::Crate)
        {
            let dir = crate::tags::crate_dir(root, &s.reference);
            let rel = format!("{dir}/Cargo.toml");
            let Some(path) = inside(root, &rel) else {
                continue;
            };
            if let Ok(text) = fs::read_to_string(path) {
                if let Some(name) = package_name(&text) {
                    by_package.insert(name, i);
                }
                manifests.push((i, rel, text));
            }
        }
    }
    let renames = crate::tags::workspace_renames(root);
    for (i, rel, text) in manifests {
        for (dep, line) in cargo_deps(&text, &renames) {
            if let Some(&j) = by_package.get(&dep) {
                found
                    .entry((i, j))
                    .or_default()
                    .push(format!("{rel}:{line}"));
            }
        }
    }
}

fn is_ident(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn file_refs(
    root: &Path,
    owner: &BTreeMap<String, usize>,
    found: &mut BTreeMap<(usize, usize), Vec<String>>,
) {
    let code = |f: &str| {
        Path::new(f)
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e, "py" | "rs" | "sh"))
    };
    let base = |f: &str| f.rsplit('/').next().unwrap_or(f).to_owned();
    // Base names of the owned code files that name one owner; two owners of one name would be a guess.
    let mut names: BTreeMap<String, Option<usize>> = BTreeMap::new();
    for (f, &o) in owner.iter().filter(|(f, _)| code(f)) {
        let b = base(f);
        if GENERIC.contains(&b.as_str()) || b.starts_with("test_") || b.len() < 8 {
            continue;
        }
        names
            .entry(b)
            .and_modify(|v| *v = v.filter(|&first| first == o))
            .or_insert(Some(o));
    }
    let names: BTreeMap<String, usize> = names
        .into_iter()
        .filter_map(|(k, v)| v.map(|o| (k, o)))
        .collect();
    let stems: BTreeMap<&str, usize> = names
        .iter()
        .filter_map(|(k, &o)| {
            k.strip_suffix(".py")
                .filter(|s| is_ident(s))
                .map(|s| (s, o))
        })
        .collect();
    for (file, &mine) in owner.iter().filter(|(f, _)| code(f)) {
        let Some(path) = inside(root, file) else {
            continue;
        };
        let Ok(text) = fs::read_to_string(path) else {
            continue;
        };
        for (n, line) in text.lines().enumerate() {
            let mut hits: BTreeSet<usize> = BTreeSet::new();
            for (start, token) in tokens(line) {
                let prev = line.get(..start).and_then(|h| h.chars().next_back());
                if matches!(prev, Some('/' | '"' | '\''))
                    && let Some(&o) = names.get(token)
                {
                    hits.insert(o);
                }
            }
            hits.extend(imported(line).filter_map(|m| stems.get(m)));
            for o in hits.into_iter().filter(|&o| o != mine) {
                found
                    .entry((mine, o))
                    .or_default()
                    .push(format!("{file}:{}", n + 1));
            }
        }
    }
}

/// The names a Python import line refers to: each dotted segment of the module and of each listed name.
fn imported(line: &str) -> impl Iterator<Item = &str> {
    let t = line.trim_start();
    let (module, list) = if let Some(rest) = t.strip_prefix("import ") {
        ("", rest)
    } else if let Some(rest) = t.strip_prefix("from ") {
        rest.split_once(" import ")
            .unwrap_or_else(|| (rest.split_whitespace().next().unwrap_or(""), ""))
    } else {
        ("", "")
    };
    let list = list.split('#').next().unwrap_or("");
    std::iter::once(module.trim())
        .chain(list.split(',').filter_map(|name| {
            // `as` and what follows it is the local name.
            name.trim_start_matches([' ', '('])
                .split([' ', ')', ';'])
                .next()
        }))
        .flat_map(|name| name.split('.'))
}

/// Runs of `[A-Za-z0-9_.-]` in a line with their byte offsets.
fn tokens(line: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in line.char_indices() {
        let word = c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-');
        match (word, start) {
            (true, None) => start = Some(i),
            (false, Some(s)) => {
                out.push((s, line.get(s..i).unwrap_or("")));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        out.push((s, line.get(s..).unwrap_or("")));
    }
    out
}

/// The undeclared couplings of one context (`from`), or of all contexts when `only` is `all`.
#[must_use]
pub fn undeclared<'a>(found: &'a [Coupling], only: &str) -> Vec<&'a Coupling> {
    found
        .iter()
        .filter(|c| !c.declared && (only == "all" || c.from == only))
        .collect()
}

/// How many couplings of one context (or of `all`) are declared.
fn declared_count(found: &[Coupling], only: &str) -> usize {
    found
        .iter()
        .filter(|c| c.declared && (only == "all" || c.from == only))
        .count()
}

/// The undeclared couplings of all contexts as errors, one per coupling, for `atlas check`.
#[must_use]
pub fn findings(found: &[Coupling]) -> Vec<Finding> {
    undeclared(found, "all")
        .into_iter()
        .map(|c| {
            Finding::error(Code::UndeclaredCoupling,
                "drift",
                format!(
                    "{} -> {} ({} place(s)): {}; declare a relation {}--<verb>--{} with a pattern, or remove the reference",
                    c.from,
                    c.to,
                    c.total,
                    c.evidence.join(", "),
                    c.from,
                    c.to
                ),
            )
        })
        .collect()
}

/// Text answer: a header with the counts, then one line per undeclared coupling.
#[must_use]
pub fn to_text(found: &[Coupling], only: &str) -> String {
    let bad = undeclared(found, only);
    let declared = declared_count(found, only);
    let mut out = format!(
        "drift {only}: {} undeclared cross-context coupling(s); {declared} declared one(s) found in the code\n",
        bad.len()
    );
    for c in bad {
        writeln!(
            out,
            "  {} -> {} ({} place(s)): {}\n    declare a relation {}--<verb>--{} with a pattern, or remove the reference",
            c.from,
            c.to,
            c.total,
            c.evidence.join(", "),
            c.from,
            c.to
        )
        .unwrap_or_default();
    }
    out
}

/// JSON answer: `{"context", "undeclared": [{"from","to","total","evidence"}], "declared": n}`.
#[must_use]
pub fn to_json(found: &[Coupling], only: &str) -> Value {
    let bad: Vec<Value> = undeclared(found, only)
        .into_iter()
        .map(|c| json!({"from": c.from, "to": c.to, "total": c.total, "evidence": c.evidence}))
        .collect();
    json!({"context": only, "undeclared": bad, "declared": declared_count(found, only)})
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inside_keeps_relative_paths_under_root() {
        let root = Path::new("/repo");
        assert_eq!(
            inside(root, "crates/a/Cargo.toml"),
            Some(PathBuf::from("/repo/crates/a/Cargo.toml"))
        );
        assert_eq!(
            inside(root, "./src/x.rs"),
            Some(PathBuf::from("/repo/./src/x.rs"))
        );
    }

    #[test]
    fn a_crate_source_at_the_root_or_in_a_top_folder_is_read() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, text: &str| {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        put(
            "Cargo.toml",
            "[package]\nname = \"shop\"\n[dependencies]\ntill = { path = \"till\" }\n",
        );
        put("till/Cargo.toml", "[package]\nname = \"till\"\n");
        let element = |id: &str, source: &str| {
            (
                format!("elements/{id}.yaml"),
                format!(
                    "id: {id}\nkind: container\nname: {id}\ntags: [context]\n\
                     sources: [{{kind: crate, ref: \"{source}\"}}]\n"
                ),
            )
        };
        let files = [
            (
                "atlas.yaml".to_owned(),
                "format: atlas/0\nworkspace: w\ntitle: W\n".to_owned(),
            ),
            element("shop", "."),
            element("till", "till"),
        ];
        let (ws, _) = crate::load::load_texts(&files).unwrap();
        assert_eq!(scan(&ws, dir.path()).len(), 1);
    }

    #[test]
    fn json_counts_only_the_asked_contexts_declared_couplings() {
        let found = [Coupling {
            from: "a".to_owned(),
            to: "b".to_owned(),
            declared: true,
            total: 1,
            evidence: Vec::new(),
        }];
        assert_eq!(to_json(&found, "a")["declared"], 1);
        assert_eq!(to_json(&found, "b")["declared"], 0);
        assert_eq!(to_json(&found, "all")["declared"], 1);
    }

    #[test]
    fn inside_rejects_paths_that_leave_root() {
        let root = Path::new("/repo");
        assert_eq!(inside(root, "../other/Cargo.toml"), None);
        assert_eq!(inside(root, "crates/../../etc/passwd"), None);
        assert_eq!(inside(root, "/etc/passwd"), None);
    }

    #[test]
    fn every_imported_module_and_name_is_a_reference() {
        let dir = tempfile::tempdir().unwrap();
        let put = |name: &str, text: &str| {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        put("till/ledger_store.py", "");
        put(
            "shop/report.py",
            "from pkg.ledger_store import total\nimport os, ledger_store as ls\nfrom pkg import (os, ledger_store)\n",
        );
        let element = |id: &str| {
            (
                format!("elements/{id}.yaml"),
                format!("id: {id}\nkind: container\nname: {id}\ntags: [context]\npaths: [{id}]\n"),
            )
        };
        let files = [
            (
                "atlas.yaml".to_owned(),
                "format: atlas/0\nworkspace: w\ntitle: W\n".to_owned(),
            ),
            element("shop"),
            element("till"),
        ];
        let (ws, _) = crate::load::load_texts(&files).unwrap();
        let found = scan(&ws, dir.path());
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].total, 3, "{found:?}");
    }

    #[expect(clippy::unwrap_used, reason = "test")]
    fn tree(files: &[(&str, &str)]) -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, text) in files {
            let path = dir.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    #[test]
    fn a_path_that_starts_with_dot_slash_matches_like_one_without() {
        let dir = tree(&[("a/helper_beta.py", "")]);
        for pattern in ["./a/*.py", "./a", "./a/helper_beta.py"] {
            assert_eq!(
                expand(dir.path(), pattern),
                ["a/helper_beta.py"],
                "{pattern}"
            );
        }
    }

    #[test]
    fn a_name_one_owner_has_twice_still_points_at_that_owner() {
        let dir = tree(&[
            ("b/src/invoice.rs", ""),
            ("b/tests/invoice.rs", ""),
            ("a/caller.rs", "include!(\"../b/src/invoice.rs\");\n"),
        ]);
        let owner: BTreeMap<String, usize> = [
            ("b/src/invoice.rs", 0),
            ("b/tests/invoice.rs", 0),
            ("a/caller.rs", 1),
        ]
        .into_iter()
        .map(|(f, o)| (f.to_owned(), o))
        .collect();
        let mut found = BTreeMap::new();
        file_refs(dir.path(), &owner, &mut found);
        assert!(found.contains_key(&(1, 0)), "{found:?}");
    }
}
