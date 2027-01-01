//! `atlas init`: draft a first model of a repo from what is in it.
//!
//! Read: Cargo workspaces (`[workspace] members`, dependencies named like another member), docker compose files
//! (services, `depends_on`, the image), `.route("/path"` calls in the Rust sources of each crate, and `CREATE TABLE`
//! statements in `.sql` files, and `SQLAlchemy` `__tablename__` declarations in `.py` files. Every element keeps a `sources:` tag for what it came from, the manifest says
//! `draft: true`, and the output is sorted, so two runs on the same repo write the same files.
//!
//! It is a heuristic: names, kinds and relations are a starting point for a human to correct, not the truth.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::drift::{cargo_deps, package_name};
use crate::query::is_valid_id;
use crate::tags::find_compose_files;

/// Directories the walks never enter (hidden ones are skipped too).
const SKIP_DIRS: [&str; 8] = [
    "venv",
    "site-packages",
    "target",
    "node_modules",
    "repos",
    "worktrees",
    "vendor",
    "dist",
];

/// Words in an image name that make a compose service a store.
const STORE_IMAGES: [&str; 8] = [
    "postgres",
    "mysql",
    "mariadb",
    "redis",
    "mongo",
    "sqlite",
    "rabbitmq",
    "memcached",
];

/// How many routes are listed in a description.
const MAX_ROUTES: usize = 12;

/// One element of the draft.
struct Draft {
    id: String,
    kind: &'static str,
    name: String,
    parent: Option<String>,
    tech: Option<String>,
    sources: Vec<(&'static str, String)>,
    description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ComposeFile {
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    services: BTreeMap<String, Option<Service>>,
}

#[derive(Debug, Deserialize)]
struct Service {
    #[serde(default)]
    image: Option<String>,
    #[serde(default)]
    depends_on: DependsOn,
}

#[derive(Debug, Default, Deserialize)]
#[serde(untagged)]
enum DependsOn {
    List(Vec<String>),
    Map(BTreeMap<String, serde_json::Value>),
    #[default]
    Nothing,
}

impl DependsOn {
    fn names(&self) -> Vec<&str> {
        match self {
            Self::List(v) => v.iter().map(String::as_str).collect(),
            Self::Map(m) => m.keys().map(String::as_str).collect(),
            Self::Nothing => Vec::new(),
        }
    }
}

/// A file-name-safe lowercase word: `a-z 0-9 .`, other runs become one `-`.
fn slug(text: &str) -> String {
    let mut out = String::new();
    for c in text.chars().map(|c| c.to_ascii_lowercase()) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' {
            out.push(c);
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_owned()
}

/// `base`, or `base-2`, `base-3`, ... when taken.
fn unique(base: String, used: &mut BTreeSet<String>) -> String {
    let id = std::iter::once(base.clone())
        .chain((2_usize..100_000).map(|n| format!("{base}-{n}")))
        .find(|c| !used.contains(c))
        .unwrap_or(base);
    used.insert(id.clone());
    id
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_owned())
}

fn rel_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .to_string_lossy()
        .replace('\\', "/")
}

/// Files under `dir` (sorted, at most `depth` folders down) that `keep` accepts.
fn files_under(dir: &Path, depth: usize, keep: &dyn Fn(&Path) -> bool, out: &mut Vec<PathBuf>) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_dir() {
            if depth > 0 && !name.starts_with('.') && !SKIP_DIRS.contains(&name) {
                files_under(&path, depth - 1, keep, out);
            }
        } else if keep(&path) {
            out.push(path);
        }
    }
}

fn has_extension(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

/// The root `Cargo.toml`; empty when it is missing or not TOML.
pub(crate) fn root_manifest(root: &Path) -> toml::Table {
    fs::read_to_string(root.join("Cargo.toml"))
        .ok()
        .and_then(|text| text.parse().ok())
        .unwrap_or_default()
}

/// The paths of `[workspace] <key>`, without a leading `./` or a trailing `/`.
fn workspace_paths<'t>(manifest: &'t toml::Table, key: &str) -> Vec<&'t str> {
    manifest
        .get("workspace")
        .and_then(|workspace| workspace.get(key))
        .and_then(toml::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(toml::Value::as_str)
        .map(crate::tags::tidy)
        .collect()
}

/// Whether Cargo leaves `dir` out of the workspace: under an `exclude` path and not listed in `members`.
pub(crate) fn excluded(manifest: &toml::Table, dir: &str) -> bool {
    let under = |key| {
        workspace_paths(manifest, key)
            .iter()
            .any(|path| Path::new(dir).starts_with(path))
    };
    under("exclude") && !under("members")
}

/// Member directories (relative to the root, sorted): `crates/*` expands to its folders with a `Cargo.toml`.
pub(crate) fn member_dirs(root: &Path) -> Vec<String> {
    let manifest = root_manifest(root);
    let mut dirs = BTreeSet::new();
    if manifest.contains_key("package") {
        dirs.insert(".".to_owned());
    }
    for pattern in workspace_paths(&manifest, "members") {
        if let Some(base) = pattern.strip_suffix("/*") {
            let mut found = Vec::new();
            files_under(
                &root.join(base),
                1,
                &|p| p.file_name().is_some_and(|n| n == "Cargo.toml"),
                &mut found,
            );
            for manifest in found {
                if let Some(dir) = manifest.parent().filter(|d| *d != root.join(base)) {
                    dirs.insert(rel_path(root, dir));
                }
            }
        } else if root.join(pattern).join("Cargo.toml").is_file() {
            dirs.insert(pattern.to_owned());
        }
    }
    dirs.into_iter()
        .filter(|dir| !excluded(&manifest, dir))
        .collect()
}

/// The paths of `.route("<path>"` calls in the Rust files under `dir`, sorted and unique.
fn routes(dir: &Path) -> BTreeSet<String> {
    let mut files = Vec::new();
    files_under(dir, 6, &|p| has_extension(p, "rs"), &mut files);
    let mut found = BTreeSet::new();
    for file in files {
        let Ok(text) = fs::read_to_string(file) else {
            continue;
        };
        for part in text.split(".route(\"").skip(1) {
            if let Some((path, _)) = part.split_once('"') {
                found.insert(path.to_owned());
            }
        }
    }
    found
}

/// The table names of `CREATE TABLE [IF NOT EXISTS] name` statements.
fn tables(text: &str) -> Vec<String> {
    let lower = text.to_ascii_lowercase();
    let mut names = Vec::new();
    for part in lower.split("create table").skip(1) {
        let rest = part.trim_start();
        let rest = rest
            .strip_prefix("if not exists")
            .map_or(rest, str::trim_start);
        let token = rest
            .split(|c: char| c.is_whitespace() || c == '(')
            .next()
            .unwrap_or("");
        let name = token
            .trim_matches(|c| matches!(c, '"' | '`' | '[' | ']'))
            .rsplit('.')
            .next()
            .unwrap_or("")
            .trim_matches(|c| matches!(c, '"' | '`' | '[' | ']'));
        if !name.is_empty() {
            names.push(name.to_owned());
        }
    }
    names
}

/// The first string literal at the start of `text` (after optional whitespace), in single or double quotes.
fn string_literal(text: &str) -> Option<(&str, &str)> {
    let text = text.trim_start();
    let quote = text.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let rest = text.strip_prefix(quote)?;
    rest.split_once(quote)
}

/// `SQLAlchemy` table names: `__tablename__ = "x"` (an optional `: str` annotation is allowed) and the Django-style
/// helper `__tablename__ = table_name("app", "x")`, which joins its two arguments with `_`. Other expressions are
/// skipped, never guessed.
fn orm_tables(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for part in text.split("__tablename__").skip(1) {
        let rest = part.trim_start();
        let rest = rest.strip_prefix(':').map_or(rest, |r| {
            // The `=` of this statement only: a later line's is another assignment.
            r.split_once('=')
                .filter(|(before, _)| !before.contains('\n'))
                .map_or(r, |(_, after)| after)
                .trim_start()
        });
        let rest = rest.strip_prefix('=').unwrap_or(rest);
        let rest = rest.trim_start();
        let name = if let Some((literal, _)) = string_literal(rest) {
            Some(literal.to_owned())
        } else if let Some(args) = rest.strip_prefix("table_name(") {
            string_literal(args).and_then(|(app, after)| {
                let after = after.trim_start().strip_prefix(',')?;
                string_literal(after).map(|(table, _)| format!("{app}_{table}"))
            })
        } else {
            None
        };
        if let Some(name) = name.filter(|n| !n.is_empty()) {
            names.push(name);
        }
    }
    names
}

struct Model {
    elements: Vec<Draft>,
    relations: BTreeSet<(String, String)>,
}

fn add_crates(root: &Path, system: &str, ws: &str, used: &mut BTreeSet<String>, m: &mut Model) {
    let mut found: Vec<(String, String, Vec<String>)> = Vec::new();
    let renames = crate::tags::workspace_renames(root);
    for dir in member_dirs(root) {
        let Ok(text) = fs::read_to_string(root.join(&dir).join("Cargo.toml")) else {
            continue;
        };
        let deps = cargo_deps(&text, &renames);
        let name = package_name(&text)
            .unwrap_or_else(|| dir.rsplit('/').next().unwrap_or(&dir).to_owned());
        found.push((dir, name, deps.into_iter().map(|(d, _)| d).collect()));
    }
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    for (dir, name, _) in &found {
        let id = unique(format!("{ws}.{}", slug(name)), used);
        ids.insert(name.clone(), id.clone());
        let base = root.join(dir);
        let is_bin = base.join("src/main.rs").is_file() || base.join("src/bin").is_dir();
        let routes = routes(&base.join("src"));
        let description = (!routes.is_empty()).then(|| {
            let shown: Vec<&str> = routes.iter().take(MAX_ROUTES).map(String::as_str).collect();
            let more = routes.len().saturating_sub(MAX_ROUTES);
            let tail = if more > 0 {
                format!(" (+{more} more)")
            } else {
                String::new()
            };
            format!("HTTP routes: {}{tail}", shown.join(", "))
        });
        m.elements.push(Draft {
            id,
            kind: if is_bin { "container" } else { "component" },
            name: name.clone(),
            parent: Some(system.to_owned()),
            tech: Some("Rust".to_owned()),
            sources: vec![("crate", dir.clone())],
            description,
        });
    }
    for (_, name, deps) in &found {
        for dep in deps {
            if let (Some(from), Some(to)) = (ids.get(name), ids.get(dep))
                && from != to
            {
                m.relations.insert((from.clone(), to.clone()));
            }
        }
    }
}

fn add_services(
    root: &Path,
    system: &str,
    ws: &str,
    used: &mut BTreeSet<String>,
    m: &mut Model,
) -> Result<(), String> {
    let mut files = Vec::new();
    find_compose_files(root, 0, &mut files);
    let mut ids: BTreeMap<String, String> = BTreeMap::new();
    let mut depends: Vec<(String, String)> = Vec::new();
    for file in files {
        let rel = rel_path(root, &file);
        let text = fs::read_to_string(&file).map_err(|e| format!("{rel}: {e}"))?;
        let parsed: ComposeFile =
            evocaslab_atlas_diagram::yaml::from_str(&text).map_err(|e| format!("{rel}: {e}"))?;
        for (name, body) in parsed.services {
            if ids.contains_key(&name) {
                continue;
            }
            let id = unique(format!("{ws}.{}", slug(&name)), used);
            ids.insert(name.clone(), id.clone());
            let image = body.as_ref().and_then(|b| b.image.clone());
            let is_store = image.as_deref().is_some_and(|i| {
                STORE_IMAGES
                    .iter()
                    .any(|s| i.to_ascii_lowercase().contains(s))
            });
            if let Some(b) = &body {
                depends.extend(
                    b.depends_on
                        .names()
                        .into_iter()
                        .map(|d| (name.clone(), d.to_owned())),
                );
            }
            m.elements.push(Draft {
                id,
                kind: if is_store { "store" } else { "container" },
                sources: vec![("compose-service", name.clone())],
                name,
                parent: Some(system.to_owned()),
                tech: image,
                description: Some(format!("Compose service in {rel}.")),
            });
        }
    }
    for (from, to) in depends {
        if let (Some(f), Some(t)) = (ids.get(&from), ids.get(&to))
            && f != t
        {
            m.relations.insert((f.clone(), t.clone()));
        }
    }
    Ok(())
}

fn add_tables(root: &Path, system: &str, ws: &str, used: &mut BTreeSet<String>, m: &mut Model) {
    let mut files = Vec::new();
    files_under(
        root,
        6,
        &|p| has_extension(p, "sql") || has_extension(p, "py"),
        &mut files,
    );
    let mut seen = BTreeSet::new();
    for file in files {
        let Ok(text) = fs::read_to_string(&file) else {
            continue;
        };
        let orm = has_extension(&file, "py");
        let found = if orm {
            orm_tables(&text)
        } else {
            tables(&text)
        };
        for table in found {
            if !seen.insert(table.clone()) {
                continue;
            }
            m.elements.push(Draft {
                id: unique(format!("{ws}.{}", slug(&table)), used),
                kind: "store",
                name: table.clone(),
                parent: Some(system.to_owned()),
                tech: Some(if orm { "SQLAlchemy table" } else { "SQL table" }.to_owned()),
                sources: vec![("table", table), ("file", rel_path(root, &file))],
                description: None,
            });
        }
    }
}

fn element_yaml(e: &Draft) -> String {
    let mut out = format!(
        "id: {}\nkind: {}\nname: {}\n",
        quoted(&e.id),
        e.kind,
        quoted(&e.name)
    );
    if let Some(parent) = &e.parent {
        writeln!(out, "parent: {}", quoted(parent)).unwrap_or_default();
    }
    if let Some(tech) = &e.tech {
        writeln!(out, "tech: {}", quoted(tech)).unwrap_or_default();
    }
    out.push_str("sources:\n");
    for (kind, reference) in &e.sources {
        writeln!(out, "  - {{kind: {kind}, ref: {}}}", quoted(reference)).unwrap_or_default();
    }
    if let Some(text) = &e.description {
        writeln!(out, "description: {}", quoted(text)).unwrap_or_default();
    }
    out
}

/// Draft the files of a workspace for the repo at `root`: `(path relative to the workspace folder, text)`, sorted by
/// path. `workspace` is the workspace name and the id of the root system.
///
/// # Errors
///
/// A message when a compose file cannot be read or parsed, or when the repo has nothing to draft from.
pub fn draft(root: &Path, workspace: &str) -> Result<Vec<(String, String)>, String> {
    let mut system = slug(workspace);
    if !is_valid_id(&system) {
        system = format!("{system}-app");
    }
    let mut used = BTreeSet::from([system.clone()]);
    let mut model = Model {
        elements: Vec::new(),
        relations: BTreeSet::new(),
    };
    add_crates(root, &system, &system, &mut used, &mut model);
    add_services(root, &system, &system, &mut used, &mut model)?;
    add_tables(root, &system, &system, &mut used, &mut model);
    if model.elements.is_empty() {
        return Err(format!(
            "nothing to draft in {}: no Cargo workspace members, compose services or CREATE TABLE statements found; write the model by hand",
            root.display()
        ));
    }
    model.elements.push(Draft {
        id: system.clone(),
        kind: "system",
        name: workspace.to_owned(),
        parent: None,
        tech: None,
        sources: vec![("folder", ".".to_owned())],
        description: Some(
            "Drafted by `evocaslab-atlas init`: check the names, kinds and relations, then remove `draft: true` from atlas.yaml."
                .to_owned(),
        ),
    });
    // With `covers`, `atlas check` reports a crate added later that no element stands for.
    let has_crates = model
        .elements
        .iter()
        .any(|e| e.sources.iter().any(|(kind, _)| *kind == "crate"));
    let covers = if has_crates {
        "covers:\n  - {kind: crate, match: \"*\"}\n"
    } else {
        ""
    };
    let mut files = vec![
        (
            "atlas.yaml".to_owned(),
            format!(
                "format: atlas/0\nworkspace: {}\ntitle: {}\ndraft: true\n",
                quoted(&system),
                quoted(&format!("{workspace} (draft)"))
            ),
        ),
        (
            "views/overview.yaml".to_owned(),
            format!(
                "id: overview\ntitle: \"Overview (draft)\"\ninclude: [{}]\n{covers}",
                quoted(&format!("parent = {system}"))
            ),
        ),
    ];
    for e in &model.elements {
        files.push((format!("elements/{}.yaml", e.id), element_yaml(e)));
    }
    for (from, to) in &model.relations {
        let id = format!("{from}--depends-on--{to}");
        files.push((
            format!("relations/{id}.yaml"),
            format!(
                "id: {}\nfrom: {}\nto: {}\nlabel: \"depends on\"\n",
                quoted(&id),
                quoted(from),
                quoted(to)
            ),
        ));
    }
    files.sort();
    Ok(files)
}

/// Write the drafted files under `out`. Refuses when `out` already holds a workspace, unless `force`; with `force`
/// the `elements`, `relations` and `views` folders are emptied first (a layout folder is kept).
///
/// # Errors
///
/// A message when the workspace exists and `force` is off, or a file cannot be written.
pub fn write(out: &Path, files: &[(String, String)], force: bool) -> Result<(), String> {
    let exists = out.join("atlas.yaml").exists();
    if exists && !force {
        return Err(format!(
            "{} already holds a workspace; edit it, or pass --force to rewrite its elements, relations and views",
            out.display()
        ));
    }
    if exists {
        for sub in ["elements", "relations", "views"] {
            let dir = out.join(sub);
            if dir.is_dir() {
                fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
        }
    }
    for (path, text) in files {
        let full = out.join(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
        }
        fs::write(&full, text).map_err(|e| format!("{}: {e}", full.display()))?;
    }
    Ok(())
}
