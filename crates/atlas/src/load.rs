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

/// Declare the rule codes once: the variant, its stable text and the general fix of the rule.
macro_rules! codes {
    ($($name:ident => $text:literal, $fix:literal;)*) => {
        /// Which rule a finding comes from. The text ([`Code::as_str`]) is part of the `--json` contract: a code is
        /// never renamed or reused.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Code {
            $(#[doc = $fix] $name,)*
        }

        impl Code {
            /// The stable text of the code.
            #[must_use]
            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$name => $text,)*
                }
            }

            /// How to fix a finding of this rule, in general; the message names the values at hand.
            #[must_use]
            pub const fn fix(self) -> &'static str {
                match self {
                    $(Self::$name => $fix,)*
                }
            }
        }
    };
}

codes! {
    ManifestUnreadable => "manifest-unreadable", "Run in a folder that holds atlas.yaml and make it valid.";
    IgnoredFile => "ignored-file", "Rename the file to *.yaml or delete it.";
    UnreadableFile => "unreadable-file", "Make the file readable UTF-8 text.";
    ParseError => "parse-error", "Fix the YAML; docs/format.md lists the fields.";
    FormatVersion => "format-version", "Set `format` to the version this atlas reads.";
    CornerRadius => "corner-radius", "Use a radius inside the allowed range.";
    DraftModel => "draft-model", "Review the drafted model, then remove `draft: true`.";
    BadId => "bad-id", "Use only a-z, 0-9, `.` and `-` in the id.";
    IdFileMismatch => "id-file-mismatch", "Make the file name and the id equal.";
    DuplicateId => "duplicate-id", "Rename one of the two.";
    UnknownReference => "unknown-reference", "Add what the reference names or fix the id.";
    ParentCycle => "parent-cycle", "Remove one `parent` link of the cycle.";
    SelfRelation => "self-relation", "Remove the relation or fix `to`.";
    RelationId => "relation-id", "Name the relation `<from>--<verb>--<to>`.";
    ViewPredicate => "view-predicate", "Give the view a valid `include` predicate.";
    EmptyView => "empty-view", "Fix the predicates so the view matches an element.";
    GuardInLabel => "guard-in-label", "Move the condition from `label` to `guard`.";
    StaleLayout => "stale-layout", "Delete the layout entry of the missing element.";
    DirectionIgnored => "direction-ignored", "Remove `direction` or set it to `LR`: `render` draws box views left to right.";
    DefaultLanguage => "default-language", "List `default-language` in `languages`.";
    MissingTranslation => "missing-translation", "Add the text in the named language.";
    ContextWithoutSource => "context-without-source", "Give the context a `sources` entry.";
    ContextWithoutPaths => "context-without-paths", "List the files and folders the context owns in `paths`.";
    Glossary => "glossary", "Give each word one filled meaning per context.";
    PatternMisplaced => "pattern-misplaced", "Drop `pattern` or tag both ends as contexts.";
    PatternMissing => "pattern-missing", "Add a `pattern` to the relation between contexts.";
    StalePage => "stale-page", "Rewrite the generated block with `--write` and commit it.";
    Icon => "icon", "Use a drawn icon name, an emoji that has one, or `none`.";
    KindTone => "kind-tone", "Use the `kind` words of the view's relations in `kind-tones`.";
    RelationColor => "relation-color", "Write the relation's `color` as `#RRGGBB`.";
    LaneOrder => "lane-order", "Use the lane names of the view's elements in `lane-order` and `lane-icons`.";
    DecisionDefault => "decision-default", "Keep one `default: true` arrow, out of a `decision` element.";
    DecisionPick => "decision-pick", "Tag the element `decision`, or drop its `decision:` block.";
    DecisionCases => "decision-cases", "Make `cases` and the guards of the outcome arrows list the same words (required for `pick: first`).";
    DecisionGuard => "decision-guard", "Give each outcome arrow a `guard` or `default: true`.";
    DecisionOutcomes => "decision-outcomes", "Give the decision one arrow per outcome, at least two.";
    DeadEnd => "dead-end", "Add the next step or tag the node `final`.";
    ClosedCycle => "closed-cycle", "Add an exit from the cycle.";
    UnitsFile => "units-file", "Fix the systemd units manifest or pass `--services`.";
    ComposeUnreadable => "compose-unreadable", "Make the compose file valid.";
    DanglingSource => "dangling-source", "Fix the source tag or remove it.";
    DanglingPath => "dangling-path", "Fix the entry of `paths` or remove it.";
    UncheckableCovers => "uncheckable-covers", "Use a `covers` kind that can be checked.";
    Uncovered => "uncovered-code", "Add an element for it or narrow `covers`.";
    StaleDependency => "stale-dependency", "Remove the relation or add the Cargo dependency.";
    UndeclaredCoupling => "undeclared-coupling", "Declare the relation or remove the reference.";
    LowOwnership => "low-ownership", "Add the missing folders to a context's `paths`.";
}

/// One problem, with the file it is in and how to fix it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    /// Error or warning.
    pub severity: Severity,
    /// The rule that found it.
    pub code: Code,
    /// File relative to the workspace folder (or a label such as `infra/services.yaml`).
    pub file: String,
    /// The line in `file`, when the rule knows it (YAML parse errors).
    pub line: Option<u32>,
    /// What is wrong and how to fix it.
    pub message: String,
}

impl Finding {
    fn new(severity: Severity, code: Code, file: String, message: String) -> Self {
        Self {
            severity,
            code,
            file,
            line: None,
            message,
        }
    }

    /// An error.
    #[must_use]
    pub fn error(code: Code, file: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Error, code, file.into(), message.into())
    }

    /// A warning.
    #[must_use]
    pub fn warning(code: Code, file: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Warning, code, file.into(), message.into())
    }

    /// A note.
    #[must_use]
    pub fn note(code: Code, file: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(Severity::Note, code, file.into(), message.into())
    }

    /// Take the line from a parser message that says `line N column M`.
    #[must_use]
    pub(crate) fn with_parser_line(mut self) -> Self {
        self.line = parser_line(&self.message);
        self
    }
}

/// The `N` of the first `line N column` in a parser message.
fn parser_line(message: &str) -> Option<u32> {
    let (_, rest) = message.split_once("line ")?;
    let (number, rest) = rest.split_once(' ')?;
    rest.starts_with("column").then(|| number.parse().ok())?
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
    #[error(
        "cannot read {path}: {source}; name the folder that holds atlas.yaml, or draft one with `evocaslab-atlas init`"
    )]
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
                Code::IgnoredFile,
                &file,
                "ignored: only *.yaml files are read; rename it or delete it",
            ));
            continue;
        }
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) => {
                findings.push(Finding::error(
                    Code::UnreadableFile,
                    &file,
                    format!("cannot read: {e}"),
                ));
                continue;
            }
        };
        match parse::<T>(&text) {
            Ok(value) => docs.push(Doc { file, value }),
            Err(e) => findings.push(
                Finding::error(
                    Code::ParseError,
                    &file,
                    format!("{e}; see docs/format.md of the atlas repository for the fields"),
                )
                .with_parser_line(),
            ),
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
                Code::IgnoredFile,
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
            Err(e) => findings.push(
                Finding::error(
                    Code::ParseError,
                    file,
                    format!("{e}; see docs/format.md of the atlas repository for the fields"),
                )
                .with_parser_line(),
            ),
        }
    }
    docs
}
