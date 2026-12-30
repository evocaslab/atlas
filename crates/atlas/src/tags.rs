//! `atlas check-tags`: resolve source tags against the real repo, and report drift the other way.
//!
//! Direction 1, tag points nowhere (error): a `repo`, `crate`, `folder`, `file`, `systemd-unit` or `compose-service`
//! tag whose target is not there. Direction 2, code with no element (warning): a view's `covers` pattern matches a
//! unit, compose service or crate that no element carries a tag for. `table` and `symbol` tags are not checked yet.
//! A `depends-on` relation between two crates that Cargo no longer has is an error too.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::load::{Code, Finding, Workspace};
use crate::model::SourceKind;

/// Where the real repo is.
#[derive(Debug, Clone)]
pub struct TagOptions {
    /// The repo root the tags are relative to.
    pub repo_root: PathBuf,
    /// The units manifest (`infra/services.yaml`).
    pub services_file: PathBuf,
    /// What `~/` means in `file` tags.
    pub home: Option<PathBuf>,
}

/// What a run did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagReport {
    /// Errors and warnings.
    pub findings: Vec<Finding>,
    /// Tags that were resolved.
    pub checked: usize,
    /// Tags of kinds with no checker yet (`table`, `symbol`).
    pub skipped: usize,
}

#[derive(Debug, Deserialize)]
struct Services {
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    units: Vec<Unit>,
}

#[derive(Debug, Deserialize)]
struct Unit {
    name: String,
}

/// The part of a compose file atlas reads: the service keys.
#[derive(Debug, Deserialize)]
pub struct Compose {
    /// Service name to its body (a service may be empty).
    #[serde(default)]
    #[serde(deserialize_with = "evocaslab_atlas_diagram::yaml::or_empty")]
    pub services: BTreeMap<String, Option<ServiceBody>>,
}

/// One compose service; only its key matters here.
#[derive(Debug, Deserialize)]
pub struct ServiceBody {
    /// The image, when the service names one (unused; keeps the body a real shape).
    #[serde(default)]
    pub image: Option<String>,
}

/// Directories the compose search never enters.
const SKIP_DIRS: [&str; 7] = [
    ".git",
    "target",
    "node_modules",
    "repos",
    ".claude",
    ".venv",
    "vendor",
];

/// Match `text` against a pattern where `*` is any run of characters.
#[must_use]
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let parts: Vec<&str> = pattern.split('*').collect();
    let Some((first, rest)) = parts.split_first() else {
        return pattern == text;
    };
    let Some(mut remaining) = text.strip_prefix(first) else {
        return false;
    };
    let Some((last, middle)) = rest.split_last() else {
        return remaining.is_empty();
    };
    for part in middle {
        match remaining.find(part) {
            Some(at) => remaining = remaining.get(at + part.len()..).unwrap_or(""),
            None => return false,
        }
    }
    remaining.ends_with(last)
}

fn unit_names(opts: &TagOptions) -> Result<BTreeSet<String>, String> {
    let text = fs::read_to_string(&opts.services_file).map_err(|e| {
        format!(
            "cannot read {}: {e}; pass --services <file> or drop the systemd-unit tags",
            opts.services_file.display()
        )
    })?;
    let services: Services = evocaslab_atlas_diagram::yaml::from_str(&text)
        .map_err(|e| format!("{}: {e}", opts.services_file.display()))?;
    Ok(services.units.into_iter().map(|u| u.name).collect())
}

fn is_compose_file(name: &str) -> bool {
    let yaml = Path::new(name)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("yaml") || e.eq_ignore_ascii_case("yml"));
    yaml && (name.starts_with("compose.") || name.starts_with("docker-compose."))
}

pub(crate) fn find_compose_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    let Ok(read) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if path.is_dir() {
            if depth < 3 && !SKIP_DIRS.contains(&name) {
                find_compose_files(&path, depth + 1, out);
            }
        } else if is_compose_file(name) {
            out.push(path);
        }
    }
}

fn compose_services(root: &Path, findings: &mut Vec<Finding>) -> (Vec<PathBuf>, BTreeSet<String>) {
    let mut files = Vec::new();
    find_compose_files(root, 0, &mut files);
    let mut names = BTreeSet::new();
    for file in &files {
        let label = file
            .strip_prefix(root)
            .unwrap_or(file)
            .display()
            .to_string();
        match fs::read_to_string(file)
            .map_err(|e| e.to_string())
            .and_then(|t| {
                evocaslab_atlas_diagram::yaml::from_str::<Compose>(&t).map_err(|e| e.to_string())
            }) {
            Ok(c) => names.extend(c.services.into_keys()),
            Err(e) => findings.push(Finding::warning(
                Code::ComposeUnreadable,
                label,
                format!("compose file not read: {e}"),
            )),
        }
    }
    (files, names)
}

fn expand(reference: &str, opts: &TagOptions) -> Option<PathBuf> {
    match reference.strip_prefix("~/") {
        Some(rest) => opts.home.as_ref().map(|h| h.join(rest)),
        None => Some(opts.repo_root.join(reference)),
    }
}

fn repo_known(ws: &Workspace, reference: &str, opts: &TagOptions) -> bool {
    if ws
        .manifest
        .value
        .sources
        .iter()
        .any(|s| s.repo == reference)
    {
        return true;
    }
    let default_registry = DEFAULT_REPO_REGISTRY.map(str::to_owned);
    let registry = ws
        .manifest
        .value
        .repo_registry
        .as_deref()
        .unwrap_or(&default_registry);
    registry
        .iter()
        .any(|entry| registry_names(&opts.repo_root.join(entry), reference))
}

/// The `repo-registry` lookup when the manifest sets none.
pub const DEFAULT_REPO_REGISTRY: [&str; 2] = ["repos", "registry/shared"];

/// Whether one `repo-registry` entry (a folder or a file) names `reference`.
fn registry_names(path: &Path, reference: &str) -> bool {
    let names = |text: &str| {
        text.lines().any(|l| {
            l.trim_end().ends_with(&format!("/{reference}"))
                || l.contains(&format!("/{reference}.git"))
        })
    };
    if path.is_file() {
        return fs::read_to_string(path).is_ok_and(|t| names(&t));
    }
    if path.join(reference).is_dir() {
        return true;
    }
    let Ok(read) = fs::read_dir(path) else {
        return false;
    };
    read.filter_map(Result::ok)
        .filter(|e| e.path().is_file())
        .filter_map(|e| fs::read_to_string(e.path()).ok())
        .any(|text| names(&text))
}

fn crate_dirs(root: &Path) -> BTreeSet<String> {
    let Ok(read) = fs::read_dir(root.join("crates")) else {
        return BTreeSet::new();
    };
    read.filter_map(Result::ok)
        .filter(|e| e.path().join("Cargo.toml").is_file())
        .filter_map(|e| e.file_name().to_str().map(|n| format!("crates/{n}")))
        .collect()
}

/// The workspace's crates as a `covers` pattern sees them: its members, and the folders of `crates/`, without what
/// the workspace excludes.
fn covered_crates(root: &Path) -> BTreeSet<String> {
    let manifest = crate::init::root_manifest(root);
    let mut all = crate_dirs(root);
    all.retain(|dir| !crate::init::excluded(&manifest, dir));
    all.extend(crate::init::member_dirs(root));
    all
}

/// A path as written by hand, without a leading `./` or a trailing `/`.
pub(crate) fn tidy(path: &str) -> &str {
    let path = path.trim_end_matches('/');
    path.strip_prefix("./").unwrap_or(path)
}

/// The folder a `crate` source means: the ref itself, or its folder under `crates/`.
pub(crate) fn crate_dir(root: &Path, reference: &str) -> String {
    let reference = tidy(reference);
    let under = format!("crates/{reference}");
    if root.join(&under).join("Cargo.toml").is_file() {
        under
    } else {
        reference.to_owned()
    }
}

/// The `package` a dependency entry names, when it renames one.
fn package_of(entry: &toml::Value) -> Option<&str> {
    entry.get("package").and_then(toml::Value::as_str)
}

/// Every package name a `Cargo.toml` depends on: the normal, dev, build and target tables, with renamed dependencies
/// (here or in `renames`, the workspace's own) under their real name. `None` when it is not TOML.
fn dependency_names(text: &str, renames: &BTreeMap<String, String>) -> Option<BTreeSet<String>> {
    let manifest: toml::Table = text.parse().ok()?;
    let targets = manifest
        .get("target")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(|all| all.values().filter_map(toml::Value::as_table));
    let names = std::iter::once(&manifest)
        .chain(targets)
        .flat_map(|table| {
            ["dependencies", "dev-dependencies", "build-dependencies"]
                .into_iter()
                .filter_map(|key| table.get(key)?.as_table())
        })
        .flatten()
        .map(|(key, entry)| package_named(key, entry, renames))
        .collect();
    Some(names)
}

/// The package a dependency entry stands for: its own `package`, the workspace's when it is inherited, else its key.
pub(crate) fn package_named(
    key: &str,
    entry: &toml::Value,
    renames: &BTreeMap<String, String>,
) -> String {
    let inherited = entry.get("workspace").and_then(toml::Value::as_bool) == Some(true);
    let from_root = renames.get(key).filter(|_| inherited).map(String::as_str);
    package_of(entry).or(from_root).unwrap_or(key).to_owned()
}

/// The renamed entries of the root `[workspace.dependencies]`: key -> package.
pub(crate) fn workspace_renames(root: &Path) -> BTreeMap<String, String> {
    crate::init::root_manifest(root)
        .get("workspace")
        .and_then(|workspace| workspace.get("dependencies"))
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
        .filter_map(|(key, entry)| Some((key.clone(), package_of(entry)?.to_owned())))
        .collect()
}

/// Whether both elements are compose services, so their `depends-on` can come from a compose file.
fn both_compose(ws: &Workspace, ids: [&str; 2]) -> bool {
    ids.iter().all(|id| {
        ws.elements.iter().any(|e| {
            e.value.id == *id
                && e.value
                    .sources
                    .iter()
                    .any(|s| s.kind == SourceKind::ComposeService)
        })
    })
}

/// The manifests of an element's `crate` sources, `None` when it has none or one cannot be read (a dangling tag,
/// reported on its own).
fn manifests(ws: &Workspace, root: &Path, id: &str) -> Option<Vec<(String, String)>> {
    let element = ws.elements.iter().find(|e| e.value.id == id)?;
    let found: Option<Vec<(String, String)>> = element
        .value
        .sources
        .iter()
        .filter(|s| s.kind == SourceKind::Crate)
        .map(|s| {
            let dir = crate_dir(root, &s.reference);
            let path = crate::drift::inside(root, &format!("{dir}/Cargo.toml"))?;
            fs::read_to_string(path).ok().map(|text| (dir, text))
        })
        .collect();
    found.filter(|f| !f.is_empty())
}

/// A `from--depends-on--to` relation between crates must be a Cargo dependency of one on the other.
fn stale_dependencies(ws: &Workspace, root: &Path, findings: &mut Vec<Finding>) {
    let renames = workspace_renames(root);
    for r in &ws.relations {
        let v = &r.value;
        if v.id != format!("{}--depends-on--{}", v.from, v.to)
            || both_compose(ws, [v.from.as_str(), v.to.as_str()])
        {
            continue;
        }
        let (Some(from), Some(to)) = (manifests(ws, root, &v.from), manifests(ws, root, &v.to))
        else {
            continue;
        };
        if from
            .iter()
            .any(|(dir, _)| to.iter().any(|(at, _)| at == dir))
        {
            continue;
        }
        let targets: BTreeSet<String> = to
            .iter()
            .filter_map(|(_, text)| crate::drift::package_name(text))
            .collect();
        if targets.is_empty()
            || from.iter().any(|(_, text)| {
                dependency_names(text, &renames).is_none_or(|names| !names.is_disjoint(&targets))
            })
        {
            continue;
        }
        let list = |all: &mut dyn Iterator<Item = &String>| {
            all.map(|s| format!("`{s}`")).collect::<Vec<_>>().join(", ")
        };
        findings.push(Finding::error(
            Code::StaleDependency,
            &r.file,
            format!(
                "relation `{}` is stale: {} has no Cargo dependency on {}; remove the relation or add the dependency",
                v.id,
                list(&mut from.iter().map(|(dir, _)| dir)),
                list(&mut targets.iter()),
            ),
        ));
    }
}

/// Each `paths:` entry must exist, and a glob must match a file. Returns how many entries were checked.
fn dangling_paths(ws: &Workspace, root: &Path, findings: &mut Vec<Finding>) -> usize {
    let mut checked = 0_usize;
    for e in &ws.elements {
        for p in &e.value.paths {
            let pat = p.trim_end_matches('/');
            let base = crate::drift::base_dir(pat);
            checked += 1;
            // A glob is only walked inside the repo, as the model's paths are not trusted: outside it, only its
            // folder is looked for.
            let walked = base.is_empty() || crate::drift::inside(root, base).is_some();
            let missing = if pat.contains('*') && walked {
                crate::drift::expand(root, p).is_empty()
            } else {
                !base.is_empty() && !root.join(base).exists()
            };
            if missing {
                findings.push(Finding::error(
                    Code::DanglingPath,
                    &e.file,
                    format!(
                        "path `{p}` of `{}` points nowhere; fix it or remove it",
                        e.value.id
                    ),
                ));
            }
        }
    }
    checked
}

/// Check every source tag of every element, then the `covers` patterns of the views.
#[must_use]
pub fn check_tags(ws: &Workspace, opts: &TagOptions) -> TagReport {
    let mut findings = Vec::new();
    let mut checked = 0_usize;
    let mut skipped = 0_usize;
    let needs = |kind: SourceKind| {
        ws.elements
            .iter()
            .any(|e| e.value.sources.iter().any(|s| s.kind == kind))
            || ws
                .views
                .iter()
                .any(|v| v.value.covers.iter().any(|c| c.kind == kind))
    };
    let units = if needs(SourceKind::SystemdUnit) {
        unit_names(opts)
            .map_err(|m| findings.push(Finding::error(Code::UnitsFile, "atlas.yaml", m)))
            .ok()
    } else {
        None
    };
    let (compose_files, compose) = if needs(SourceKind::ComposeService) {
        compose_services(&opts.repo_root, &mut findings)
    } else {
        (Vec::new(), BTreeSet::new())
    };
    let crates = crate_dirs(&opts.repo_root);

    for e in &ws.elements {
        for s in &e.value.sources {
            let r = s.reference.as_str();
            let ok = match s.kind {
                SourceKind::Table | SourceKind::Symbol => {
                    skipped += 1;
                    continue;
                }
                SourceKind::Repo => repo_known(ws, r, opts),
                SourceKind::Crate => {
                    crates.contains(r)
                        || crates.contains(&format!("crates/{r}"))
                        || opts.repo_root.join(r).join("Cargo.toml").is_file()
                }
                SourceKind::Folder => expand(r, opts).is_some_and(|p| p.is_dir()),
                SourceKind::File => expand(r, opts).is_some_and(|p| p.exists()),
                SourceKind::SystemdUnit => match &units {
                    Some(u) => u.contains(r),
                    None => continue,
                },
                SourceKind::ComposeService => {
                    if compose_files.is_empty() {
                        findings.push(Finding::error(Code::DanglingSource,
                            &e.file,
                            format!("compose-service `{r}`: no compose file found under {}; fix the tag or add the compose file", opts.repo_root.display()),
                        ));
                        continue;
                    }
                    compose.contains(r)
                }
            };
            checked += 1;
            if !ok {
                findings.push(Finding::error(Code::DanglingSource,
                    &e.file,
                    format!("{} `{r}` points nowhere; fix the ref or remove the source tag (element `{}`)", s.kind.as_str(), e.value.id),
                ));
            }
        }
    }

    covers(
        ws,
        units.as_ref(),
        &compose,
        &covered_crates(&opts.repo_root),
        &mut findings,
    );
    stale_dependencies(ws, &opts.repo_root, &mut findings);
    checked += dangling_paths(ws, &opts.repo_root, &mut findings);
    findings
        .sort_by(|a, b| (&a.file, a.severity, &a.message).cmp(&(&b.file, b.severity, &b.message)));
    TagReport {
        findings,
        checked,
        skipped,
    }
}

fn covers(
    ws: &Workspace,
    units: Option<&BTreeSet<String>>,
    compose: &BTreeSet<String>,
    crates: &BTreeSet<String>,
    findings: &mut Vec<Finding>,
) {
    for v in &ws.views {
        for c in &v.value.covers {
            let candidates: &BTreeSet<String> = match c.kind {
                SourceKind::SystemdUnit => match units {
                    Some(u) => u,
                    None => continue,
                },
                SourceKind::ComposeService => compose,
                SourceKind::Crate => crates,
                SourceKind::Repo
                | SourceKind::Folder
                | SourceKind::File
                | SourceKind::Table
                | SourceKind::Symbol => {
                    findings.push(Finding::warning(Code::UncheckableCovers,
                        &v.file,
                        format!("covers kind `{}` cannot be checked; use systemd-unit, compose-service or crate", c.kind.as_str()),
                    ));
                    continue;
                }
            };
            for name in candidates.iter().filter(|n| glob_match(&c.pattern, n)) {
                let tagged = ws.elements.iter().any(|e| {
                    e.value.sources.iter().any(|s| {
                        s.kind == c.kind
                            && (s.reference == *name
                                || (c.kind == SourceKind::Crate
                                    && (tidy(&s.reference) == name
                                        || format!("crates/{}", tidy(&s.reference)) == *name)))
                    })
                });
                if !tagged {
                    findings.push(Finding::warning(Code::Uncovered,
                        &v.file,
                        format!(
                            "{} `{name}` has no element but view `{}` claims to cover `{}`; add an element with a {} source tag or narrow `covers`",
                            c.kind.as_str(),
                            v.value.id,
                            c.pattern,
                            c.kind.as_str()
                        ),
                    ));
                }
            }
        }
    }
}
