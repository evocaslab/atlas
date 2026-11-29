//! Reading a workspace folder into [`Workspace`], and the [`Finding`] every check reports.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;

use crate::model::{Element, Layout, Manifest, Relation, View};

/// How bad a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// The model or the code is wrong; the command exits 1.
    Error,
    /// Worth fixing; the command still exits 0 (1 with `--strict`).
    Warning,
    /// Information only; never fails a command.
    Note,
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Error => "error",
            Self::Warning => "warning",
            Self::Note => "note",
        })
    }
}

/// One problem, with the file it is in and how to fix it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Error or warning.
    pub severity: Severity,
    /// File relative to the workspace folder (or a label such as `infra/services.yaml`).
    pub file: String,
    /// What is wrong and how to fix it.
    pub message: String,
}

impl Finding {
    /// An error.
    #[must_use]
    pub fn error(file: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            file: file.into(),
            message: message.into(),
        }
    }

    /// A warning.
    #[must_use]
    pub fn warning(file: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            file: file.into(),
            message: message.into(),
        }
    }
}

impl Finding {
    /// A note.
    #[must_use]
    pub fn note(file: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Note,
            file: file.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}: {}", self.severity, self.file, self.message)
    }
}

/// A parsed file with the path it came from (relative to the workspace folder).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doc<T> {
    /// Relative path with `/` separators, for messages.
    pub file: String,
    /// The parsed content.
    pub value: T,
}

/// The whole model of one workspace folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workspace {
    /// The folder holding `atlas.yaml`.
    pub dir: PathBuf,
    /// The manifest.
    pub manifest: Doc<Manifest>,
    /// Elements, sorted by file name.
    pub elements: Vec<Doc<Element>>,
    /// Relations, sorted by file name.
    pub relations: Vec<Doc<Relation>>,
    /// Views, sorted by file name.
    pub views: Vec<Doc<View>>,
    /// Layout sidecars, sorted by file name.
    pub layouts: Vec<Doc<Layout>>,
}

/// Why a workspace could not be read at all.
#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    /// `atlas.yaml` is missing or unreadable.
    #[error("cannot read {path}: {source}; run atlas in a folder that holds atlas.yaml")]
    Manifest {
        /// The manifest path.
        path: PathBuf,
        /// The IO error.
        source: std::io::Error,
    },
    /// `atlas.yaml` is not valid.
    #[error("{path}: {message}")]
    ManifestParse {
        /// The manifest path.
        path: PathBuf,
        /// The parser message.
        message: String,
    },
}

fn parse<T: DeserializeOwned>(text: &str) -> Result<T, evocaslab_atlas_diagram::yaml::YamlError> {
    evocaslab_atlas_diagram::yaml::from_str_strict(text)
}

/// Read every file of a workspace folder. Files that fail to parse become findings; the rest still load.
///
/// # Errors
///
/// [`LoadError`] when `atlas.yaml` cannot be read or parsed (nothing else can be checked then).
pub fn load(dir: &Path) -> Result<(Workspace, Vec<Finding>), LoadError> {
    let manifest_path = dir.join("atlas.yaml");
    let text = fs::read_to_string(&manifest_path).map_err(|source| LoadError::Manifest {
        path: manifest_path.clone(),
        source,
    })?;
    let manifest: Manifest = parse(&text).map_err(|e| LoadError::ManifestParse {
        path: manifest_path.clone(),
        message: e.to_string(),
    })?;
    let mut findings = Vec::new();
    let ws = Workspace {
        dir: dir.to_path_buf(),
        manifest: Doc {
            file: "atlas.yaml".to_owned(),
            value: manifest,
        },
        elements: load_folder(dir, "elements", &mut findings),
        relations: load_folder(dir, "relations", &mut findings),
        views: load_folder(dir, "views", &mut findings),
        layouts: load_folder(dir, "layout", &mut findings),
    };
    Ok((ws, findings))
}

fn load_folder<T: DeserializeOwned>(
    dir: &Path,
    sub: &str,
    findings: &mut Vec<Finding>,
) -> Vec<Doc<T>> {
    let folder = dir.join(sub);
    let Ok(read) = fs::read_dir(&folder) else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    let mut docs = Vec::new();
    for path in paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let file = format!("{sub}/{name}");
        if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
            findings.push(Finding::warning(
                &file,
                "ignored: only *.yaml files are read; rename it or delete it",
            ));
            continue;
        }
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                findings.push(Finding::error(&file, format!("cannot read: {e}")));
                continue;
            }
        };
        match parse::<T>(&text) {
            Ok(value) => docs.push(Doc { file, value }),
            Err(e) => findings.push(Finding::error(
                &file,
                format!("{e}; see docs/format.md of the atlas repository for the fields"),
            )),
        }
    }
    docs
}

/// The workspace file name that marks a folder.
pub const MANIFEST: &str = "atlas.yaml";

/// The files of the workspace whose manifest sits at `manifest` among tracked `files` (`(path, text)` pairs of a
/// whole repo), with paths relative to the workspace folder and only what [`load_texts`] reads.
#[must_use]
pub fn workspace_files(files: &[(String, String)], manifest: &str) -> Vec<(String, String)> {
    let prefix = manifest.strip_suffix(MANIFEST).unwrap_or_default();
    files
        .iter()
        .filter_map(|(p, t)| {
            let rel = p.strip_prefix(prefix)?;
            let top = rel.split('/').next().unwrap_or_default();
            let ok = rel == MANIFEST
                || (matches!(top, "elements" | "relations" | "views" | "layout")
                    && rel.matches('/').count() == 1);
            ok.then(|| (rel.to_owned(), t.clone()))
        })
        .collect()
}

/// Read a workspace from files already in memory: `files` are `(path relative to the workspace folder, text)`, for
/// example blobs read from a branch's tree. Same rules as [`load`]; the workspace folder is empty.
///
/// # Errors
///
/// [`LoadError::ManifestParse`] when `atlas.yaml` is missing or not valid.
pub fn load_texts(files: &[(String, String)]) -> Result<(Workspace, Vec<Finding>), LoadError> {
    let manifest_path = PathBuf::from("atlas.yaml");
    let text = files
        .iter()
        .find(|(p, _)| p == "atlas.yaml")
        .map(|(_, t)| t.as_str())
        .ok_or_else(|| LoadError::ManifestParse {
            path: manifest_path.clone(),
            message: "atlas.yaml is missing".to_owned(),
        })?;
    let manifest: Manifest = parse(text).map_err(|e| LoadError::ManifestParse {
        path: manifest_path.clone(),
        message: e.to_string(),
    })?;
    let mut findings = Vec::new();
    let ws = Workspace {
        dir: PathBuf::new(),
        manifest: Doc {
            file: "atlas.yaml".to_owned(),
            value: manifest,
        },
        elements: texts_in(files, "elements", &mut findings),
        relations: texts_in(files, "relations", &mut findings),
        views: texts_in(files, "views", &mut findings),
        layouts: texts_in(files, "layout", &mut findings),
    };
    Ok((ws, findings))
}

fn texts_in<T: DeserializeOwned>(
    files: &[(String, String)],
    sub: &str,
    findings: &mut Vec<Finding>,
) -> Vec<Doc<T>> {
    let prefix = format!("{sub}/");
    let mut entries: Vec<&(String, String)> = files
        .iter()
        .filter(|(p, _)| p.strip_prefix(&prefix).is_some_and(|n| !n.contains('/')))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut docs = Vec::new();
    for (file, text) in entries {
        if Path::new(file).extension().is_none_or(|e| e != "yaml") {
            findings.push(Finding::warning(
                file,
                "ignored: only *.yaml files are read; rename it or delete it",
            ));
            continue;
        }
        match parse::<T>(text) {
            Ok(value) => docs.push(Doc {
                file: file.clone(),
                value,
            }),
            Err(e) => findings.push(Finding::error(
                file,
                format!("{e}; see docs/format.md of the atlas repository for the fields"),
            )),
        }
    }
    docs
}
