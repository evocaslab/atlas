//! The command-line interface behind the `evocaslab-atlas` binary: `validate`, `check-tags`, `check`, `init`,
//! `export mermaid|plantuml|likec4|diagram`, `render`, `query`, `walk`, `diff`, `agent-help`. [`main`] parses the arguments
//! and runs one.
//!
//! Exit codes: 0 clean, 1 findings (errors; warnings too with `--strict`) or another failure, 2 bad arguments or
//! could not check: `atlas.yaml`, a `--repo-root`, `--services` or `--page` file or the `init` repo is missing or
//! unreadable.
//! Every `--json` object carries `schema_version` ([`JSON_SCHEMA_VERSION`]); `validate`, `check-tags` and `check`
//! put their findings in it as `diagnostics`.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::agent::{self, Question};
use crate::context;
use crate::diff;
use crate::drift;
use crate::export;
use crate::failures;
use crate::init;
use crate::load::{self, Code, Finding, Severity, Workspace};
use crate::render;
use crate::tags::{self, TagOptions};
use crate::validate;
use crate::walk;
use clap::{Args, Parser, Subcommand, ValueEnum};

/// `atlas check` fails when fewer percent of the tracked files than this are owned by a context.
const MIN_OWNED_PERCENT: usize = 92;

/// The version of the `--json` output shape; every `--json` object carries it as `schema_version`. A removed or
/// renamed key raises it; an added key does not.
pub const JSON_SCHEMA_VERSION: u32 = 1;

/// Exit code for "could not check": an input the command was asked to read is missing or unreadable.
const NOT_RUN: u8 = 2;

/// Why a command stopped before it had a verdict: the message for stderr and whether an input could not be read.
#[derive(Debug)]
struct Failure {
    message: String,
    not_run: bool,
}

impl Failure {
    /// The input at `path` is missing or unreadable.
    fn input(path: &Path, error: &io::Error) -> Self {
        Self {
            message: format!("{}: {error}", path.display()),
            not_run: true,
        }
    }

    fn code(&self) -> ExitCode {
        if self.not_run {
            ExitCode::from(NOT_RUN)
        } else {
            ExitCode::FAILURE
        }
    }
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Self {
            message,
            not_run: false,
        }
    }
}

impl From<load::LoadError> for Failure {
    fn from(error: load::LoadError) -> Self {
        Self {
            not_run: matches!(error, load::LoadError::Manifest { .. }),
            message: error.to_string(),
        }
    }
}

/// The text `evocaslab-atlas agent-help` prints: the commands, flags, exit codes and JSON contract for an agent.
const AGENT_HELP: &str = "\
evocaslab-atlas: the architecture model as files (atlas.yaml plus element, relation, view and layout files).

Commands (the workspace argument defaults to docs/atlas):
  validate [WS] [--strict] [--json]        parse and check the model; one summary line on stdout, findings on stderr
  check-tags [WS] [--repo-root R] [--services F] [--strict] [--json]
                                           resolve source tags against the repo; report code no element covers
  check [WS] [--repo-root R] [--services F] [--strict] [--json]
                                           validate + check-tags + the cross-context drift check
  query QUESTION ID [WS] [--json] [--repo-root R] [--strict]
                                           QUESTION: depends-on, used-by, impact, drift (ID: context or all), where (ID: path)
  summary VIEW [WS]                        a short text of one view, to read before changing code
  diff REV_A REV_B [WS] [--json] [--render DIR]
                                           what changed in the model between two git revisions
  context-map [WS] [--page F [--write]]    DDD context map tables; check or rewrite a page's generated tables
  failures [WS] [--page F [--write]]       the workflow failure table
  walk VIEW [WS] [--answers D=G,G]         follow a flow view with given answers
  export mermaid|plantuml|likec4|diagram   write the model as text
  render ...                               draw one view (SVG or the interactive page)
  init [REPO] [-o DIR] [--name N] [--force]
                                           draft a first model from a repo
  schema KIND [-o FILE]                    the JSON Schema of one file kind
  agent-help                               this text
Run `evocaslab-atlas <command> --help` for every flag.

Exit codes:
  0  clean
  1  findings (errors; warnings too with --strict), an undeclared coupling with `query drift --strict`,
     or another failure (an invalid atlas.yaml is a finding)
  2  bad arguments, or could not check: atlas.yaml, a --repo-root, --services or --page file, or the init repo
     is missing or unreadable

JSON contract (every `--json`):
  stdout holds one JSON object and a newline; messages go to stderr. `query` and `summary` refuse a workspace with errors and print them
  there; `diff` also sends findings there.
  Every object has \"schema_version\" (an integer, now 1). An added key keeps the version; a removed or renamed key
  raises it. Read the keys you need and ignore the rest.
  `validate`, `check-tags` and `check` answer: command, ok (false exactly when the exit code is not 0), workspace (null
  when atlas.yaml is unreadable), summary {errors, warnings, notes} and diagnostics, a list of
  {severity (error, warning, note), code (a stable rule name), file, line (null when unknown), message, fix}.
  A --repo-root or --services that cannot be read exits 2 with a message on stderr and no object.
";

/// Architecture model as files: validate it, check it against the code, export it.
#[derive(Debug, Parser)]
#[command(
    name = "evocaslab-atlas",
    version = env!("ATLAS_VERSION"),
    about,
    after_help = "Example, in the root of a repo:\n  evocaslab-atlas init\n  evocaslab-atlas check\n  evocaslab-atlas render overview --format svg -o overview.svg"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// The drift hook in one command: validate, check-tags and the cross-context drift check (exit 1 on any error).
    Check(TagArgs),
    /// Draft a first model of a repo from its Cargo workspace, compose files, HTTP routes and SQL tables.
    Init(InitArgs),
    /// Parse the workspace and check ids, references, duplicates, views, layouts and imports.
    Validate(CheckArgs),
    /// Resolve source tags against the real repo, and report code that no element covers.
    CheckTags(TagArgs),
    /// Write the model as text: Mermaid flowcharts or a `LikeC4` file.
    Export {
        #[command(subcommand)]
        format: Format,
    },
    /// Draw one view with `evocaslab-atlas-diagram` (export, layers layout, SVG or the interactive page) in one step.
    Render(RenderArgs),
    /// Ask the model: what an element depends on, what uses it, what a change to it can break.
    Query(QueryArgs),
    /// A short text for one view, for an agent to read before it changes code.
    Summary(SummaryArgs),
    /// What changed in the model between two git revisions; `--render` draws only the changed views.
    Diff(DiffArgs),
    /// DDD context map: print the tables the model gives, or check/write them in a page (`--page`).
    ContextMap(ContextMapArgs),
    /// The workflow failure table: print it, or check/write it in a page (`--page`).
    Failures(ContextMapArgs),
    /// Follow one path through a flow view with given answers, e.g. `--answers gate=no,no,yes`.
    Walk(WalkArgs),
    /// Print the JSON Schema of one file kind (for editors; `validate` stays the authority).
    Schema(SchemaArgs),
    /// Plain text for an agent: the commands, flags, exit codes and the `--json` contract (`schema_version`).
    AgentHelp,
}

#[derive(Debug, Args)]
struct SchemaArgs {
    /// The file kind: manifest (`atlas.yaml`), element, relation, view or layout.
    #[arg(value_parser = clap::builder::PossibleValuesParser::new(crate::schema::KINDS))]
    kind: String,
    /// Write here instead of standard output.
    #[arg(long, short)]
    output: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct InitArgs {
    /// The repo root to read.
    #[arg(default_value = ".")]
    repo: PathBuf,
    /// Where to write the workspace (default: `<repo>/docs/atlas`).
    #[arg(long, short)]
    output: Option<PathBuf>,
    /// The workspace name and root element id (default: the repo folder name).
    #[arg(long)]
    name: Option<String>,
    /// Rewrite an existing workspace (its elements, relations and views are replaced).
    #[arg(long)]
    force: bool,
}

#[derive(Debug, Args)]
struct WalkArgs {
    /// The flow view id.
    view: String,
    /// The folder holding `atlas.yaml`.
    #[arg(default_value = "docs/atlas")]
    workspace: PathBuf,
    /// Answers for decisions as `decision=guard,guard,...` (a decision id or its last part); repeat for more.
    #[arg(long = "answers")]
    answers: Vec<String>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum QuestionArg {
    /// Everything the element reaches through relations.
    DependsOn,
    /// Everything that reaches the element through relations.
    UsedBy,
    /// Everything that reaches the element or its children.
    Impact,
    /// Cross-context references in the code that no relation declares (id: a context, or `all`).
    Drift,
    /// Which context owns a repo-relative path (id: the path): owner, relations, words and links.
    Where,
}

#[derive(Debug, Args)]
struct QueryArgs {
    /// The question.
    question: QuestionArg,
    /// The element id (`drift`: a context id, or `all`).
    id: String,
    /// The folder holding `atlas.yaml`.
    #[arg(default_value = "docs/atlas")]
    workspace: PathBuf,
    /// Print JSON instead of text.
    #[arg(long)]
    json: bool,
    /// `drift`: the repo root the context `paths` are relative to (default: the nearest parent with a `.git`).
    #[arg(long)]
    repo_root: Option<PathBuf>,
    /// `drift`: exit 1 when an undeclared coupling is found.
    #[arg(long)]
    strict: bool,
}

#[derive(Debug, Args)]
struct ContextMapArgs {
    /// The folder holding `atlas.yaml`.
    #[arg(default_value = "docs/atlas")]
    workspace: PathBuf,
    /// The page whose generated tables (between `<!-- atlas:NAME begin/end -->` markers) are written or checked.
    #[arg(long, value_name = "FILE")]
    page: Option<PathBuf>,
    /// Rewrite the generated tables of `--page` from the model.
    #[arg(long, requires = "page")]
    write: bool,
}

#[derive(Debug, Args)]
struct SummaryArgs {
    /// The view id.
    view: String,
    /// The folder holding `atlas.yaml`.
    #[arg(default_value = "docs/atlas")]
    workspace: PathBuf,
}

#[derive(Debug, Args)]
struct DiffArgs {
    /// The older revision (commit, branch or tag).
    rev_a: String,
    /// The newer revision.
    rev_b: String,
    /// The folder holding `atlas.yaml`, inside a git repo.
    #[arg(default_value = "docs/atlas")]
    workspace: PathBuf,
    /// Print JSON instead of text.
    #[arg(long)]
    json: bool,
    /// Write the changed views of `rev_b` as `<DIR>/<view>.svg`.
    #[arg(long, value_name = "DIR")]
    render: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct CheckArgs {
    /// The folder holding `atlas.yaml`.
    #[arg(default_value = "docs/atlas")]
    workspace: PathBuf,
    /// Exit 1 on warnings too.
    #[arg(long)]
    strict: bool,
    /// Print one JSON object with the findings as `diagnostics` instead of text.
    #[arg(long)]
    json: bool,
}

#[derive(Debug, Args)]
struct TagArgs {
    #[command(flatten)]
    check: CheckArgs,
    /// The repo root the tags are relative to (default: the nearest parent of the workspace with a `.git`).
    #[arg(long)]
    repo_root: Option<PathBuf>,
    /// The systemd units manifest (default: `<repo root>/infra/services.yaml`).
    #[arg(long)]
    services: Option<PathBuf>,
}

#[derive(Debug, Subcommand)]
enum Format {
    /// One flowchart per view.
    Mermaid(ExportArgs),
    /// One `@startuml` block per view.
    Plantuml(ExportArgs),
    /// One `.c4` file with the model and its views.
    Likec4(ExportArgs),
    /// One view as an `evocaslab-atlas-diagram` model (render it with `evocaslab-atlas-diagram render`).
    Diagram(DiagramArgs),
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum RenderFormat {
    /// The one-file interactive page.
    Html,
    /// A static picture.
    Svg,
}

#[derive(Debug, Args)]
struct RenderArgs {
    /// The view to draw.
    view: String,
    /// The folder holding `atlas.yaml`.
    #[arg(default_value = "docs/atlas")]
    workspace: PathBuf,
    /// What to write.
    #[arg(long, value_enum, default_value = "html")]
    format: RenderFormat,
    /// Write here instead of standard output (the path is printed).
    #[arg(long, short)]
    output: Option<PathBuf>,
    /// Language of the texts of a flowchart view: the `labels:` entry of that language, else the default text.
    #[arg(long)]
    lang: Option<String>,
    /// Draw the view title as a heading (a flowchart has none by default).
    #[arg(long)]
    title: bool,
    /// Colours of a flowchart: `auto` follows the reader's light or dark setting.
    #[arg(long, value_enum, default_value = "auto")]
    theme: RenderTheme,
    /// Flowcharts: embed a small `<style>` and `<script>` in the SVG (hover or focus lights a box and its neighbours;
    /// a play button steps through the path). The picture stays complete without the script.
    #[arg(long)]
    interactive: bool,
    /// Box views: cut a long chain into rows. A number of steps per row, a target shape such as `16:9` (slide) or
    /// `9:16` (phone), or `none`. Overrides the view's `wrap`.
    #[arg(long)]
    wrap: Option<crate::model::Wrap>,
    /// SVG: mark the picture for a document that holds several. Every id starts with the prefix (the view id when
    /// none is given), each box has the id `<prefix>/<element id>` and its tags in `data-atlas-tags`, and a box with
    /// an inside view names it in `data-atlas-view`.
    #[arg(long, num_args = 0..=1, default_missing_value = "", value_name = "PREFIX")]
    id_prefix: Option<String>,
    /// SVG with `--id-prefix`: make each box a link to the `ref` of its element's first link of this kind (one kind
    /// per language or target works: `page-en`, `page-uk`).
    #[arg(long, value_name = "KIND", requires = "id_prefix")]
    links: Option<String>,
}

/// `--theme` of `atlas render`.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum RenderTheme {
    /// Light colours, switched to dark by `prefers-color-scheme`.
    Auto,
    /// Light colours only.
    Light,
    /// Dark colours only.
    Dark,
}

#[derive(Debug, Args)]
struct DiagramArgs {
    /// The view to export.
    view: String,
    /// The folder holding `atlas.yaml`.
    #[arg(default_value = "docs/atlas")]
    workspace: PathBuf,
    /// Write the model here instead of standard output.
    #[arg(long, short)]
    output: Option<PathBuf>,
}

#[derive(Debug, Args)]
struct ExportArgs {
    /// The folder holding `atlas.yaml`.
    #[arg(default_value = "docs/atlas")]
    workspace: PathBuf,
    /// Export only this view.
    #[arg(long)]
    view: Option<String>,
}

/// Parse the process arguments, run the command and return its exit code (the whole `evocaslab-atlas` binary).
pub fn main() -> ExitCode {
    let cli = Cli::parse();
    let mut out = io::stdout().lock();
    let mut err = io::stderr().lock();
    match run(cli.command, &mut out, &mut err) {
        Ok(code) => code,
        Err(failure) => {
            writeln!(err, "atlas: {}", failure.message).unwrap_or_default();
            failure.code()
        }
    }
}

fn run(command: Command, out: &mut dyn Write, err: &mut dyn Write) -> Result<ExitCode, Failure> {
    match command {
        Command::Validate(args) => {
            let (ws, mut findings) = match load_reported(&args, "validate", out)? {
                Ok(loaded) => loaded,
                Err(code) => return Ok(code),
            };
            findings.extend(validate::validate(&ws));
            let summary = format!(
                "{} elements, {} relations, {} views, {} layouts",
                ws.elements.len(),
                ws.relations.len(),
                ws.views.len(),
                ws.layouts.len()
            );
            report(&ws, "validate", &summary, &findings, args.mode(), out, err)
        }
        Command::CheckTags(args) => {
            require_inputs(args.repo_root.as_deref(), args.services.as_deref())?;
            let (ws, load_findings) = match load_reported(&args.check, "check-tags", out)? {
                Ok(loaded) => loaded,
                Err(code) => return Ok(code),
            };
            let root = match args.repo_root {
                Some(r) => r,
                None => find_repo_root(&args.check.workspace),
            };
            let services = args
                .services
                .unwrap_or_else(|| root.join("infra/services.yaml"));
            let opts = TagOptions {
                repo_root: root,
                services_file: services,
                home: std::env::var_os("HOME").map(PathBuf::from),
            };
            let result = tags::check_tags(&ws, &opts);
            let summary = format!(
                "{} tags resolved, {} not checkable (table, symbol)",
                result.checked, result.skipped
            );
            let mut findings: Vec<Finding> = load_findings;
            findings.extend(result.findings);
            report(
                &ws,
                "check-tags",
                &summary,
                &findings,
                args.check.mode(),
                out,
                err,
            )
        }
        Command::Check(args) => run_check(&args, out, err),
        Command::Init(args) => run_init(&args, out),
        Command::Query(args) => run_query(&args, out, err),
        Command::Summary(args) => {
            let ws = load_checked(&args.workspace, err)?;
            let text = agent::summary(&ws, &args.view).map_err(|e| e.to_string())?;
            out.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Diff(args) => run_diff(&args, out, err),
        Command::ContextMap(args) => run_context_map(&args, out, err),
        Command::Failures(args) => run_failures(&args, out, err),
        Command::Walk(args) => run_walk(&args, out, err),
        Command::Schema(args) => {
            let text = crate::schema::json(&args.kind)
                .ok_or_else(|| format!("unknown file kind `{}`", args.kind))?;
            match &args.output {
                Some(path) => {
                    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
                }
                None => out.write_all(text.as_bytes()).map_err(|e| e.to_string())?,
            }
            Ok(ExitCode::SUCCESS)
        }
        Command::Export { format } => run_export(format, out, err),
        Command::Render(args) => run_render(&args, out, err),
        Command::AgentHelp => {
            out.write_all(AGENT_HELP.as_bytes())
                .map_err(|e| e.to_string())?;
            Ok(ExitCode::SUCCESS)
        }
    }
}

fn run_check(
    args: &TagArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, Failure> {
    require_inputs(args.repo_root.as_deref(), args.services.as_deref())?;
    let (ws, mut findings) = match load_reported(&args.check, "check", out)? {
        Ok(loaded) => loaded,
        Err(code) => return Ok(code),
    };
    findings.extend(validate::validate(&ws));
    let root = args
        .repo_root
        .clone()
        .unwrap_or_else(|| find_repo_root(&args.check.workspace));
    let opts = TagOptions {
        services_file: args
            .services
            .clone()
            .unwrap_or_else(|| root.join("infra/services.yaml")),
        home: std::env::var_os("HOME").map(PathBuf::from),
        repo_root: root.clone(),
    };
    let tag_result = tags::check_tags(&ws, &opts);
    let (checked, skipped) = (tag_result.checked, tag_result.skipped);
    findings.extend(tag_result.findings);
    let found = drift::scan(&ws, &root);
    findings.extend(drift::findings(&found));
    let share = owned_share_text(&ws, &root, &mut findings);
    let summary = format!(
        "{} elements, {} relations, {} views; {checked} tags resolved, {skipped} not checkable; {} cross-context couplings found in the code{share}",
        ws.elements.len(),
        ws.relations.len(),
        ws.views.len(),
        found.len()
    );
    report(
        &ws,
        "check",
        &summary,
        &findings,
        args.check.mode(),
        out,
        err,
    )
}

/// Whether a tracked file is code: the files a context is meant to own (docs, backlog items and data are not).
fn is_code_file(path: &str) -> bool {
    let p = Path::new(path);
    p.file_name().and_then(|n| n.to_str()) == Some("justfile")
        || p.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| matches!(e, "rs" | "py" | "sh" | "ts" | "vue" | "just"))
}

/// The code files git tracks under `root` (repo-relative), or `None` when `root` is not a git checkout.
fn tracked_files(root: &Path) -> Option<Vec<String>> {
    // A hook runs with GIT_DIR and GIT_INDEX_FILE of the commit in progress; `root` is what is asked about.
    let output = std::process::Command::new("git")
        .env_remove("GIT_DIR")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_WORK_TREE")
        // `root` may be a hostile checkout: its .git/config must not run a command (`core.fsmonitor`).
        .args(["-c", "core.fsmonitor=false"])
        .arg("-C")
        .arg(root)
        .args(["ls-files", "-z"])
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    let text = String::from_utf8_lossy(&output.stdout);
    Some(
        text.split('\0')
            .filter(|f| is_code_file(f))
            .map(str::to_owned)
            .collect(),
    )
}

/// For a workspace with contexts: `; N of M code files (P %) owned by a context`, and an error finding below
/// [`MIN_OWNED_PERCENT`]. Empty for a workspace without contexts or a root that is not a git checkout.
fn owned_share_text(ws: &Workspace, root: &Path, findings: &mut Vec<Finding>) -> String {
    if context::contexts(ws).is_empty() {
        return String::new();
    }
    let Some(files) = tracked_files(root) else {
        return String::new();
    };
    let (owned, total) = agent::owned_share(ws, &files);
    if total == 0 {
        return String::new();
    }
    let percent = owned * 100 / total;
    if percent < MIN_OWNED_PERCENT {
        findings.push(Finding::error(Code::LowOwnership,
            "contexts",
            format!(
                "only {percent} % of the {total} tracked code files are owned by a context (minimum {MIN_OWNED_PERCENT} %); add the missing folders to a context's `paths:`"
            ),
        ));
    }
    format!("; {owned} of {total} code files ({percent} %) owned by a context")
}

fn run_init(args: &InitArgs, out: &mut dyn Write) -> Result<ExitCode, Failure> {
    let root = args
        .repo
        .canonicalize()
        .map_err(|e| Failure::input(&args.repo, &e))?;
    // A file or a folder that cannot be listed is a bad input, not a repo with nothing to draft.
    std::fs::read_dir(&root).map_err(|e| Failure::input(&args.repo, &e))?;
    let name = args.name.clone().unwrap_or_else(|| {
        root.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("repo")
            .to_owned()
    });
    let files = init::draft(&root, &name)?;
    let target = args
        .output
        .clone()
        .unwrap_or_else(|| root.join("docs/atlas"));
    init::write(&target, &files, args.force)?;
    writeln!(
        out,
        "atlas init: wrote {} files to {} (draft: true); run `evocaslab-atlas check {}` and review the model",
        files.len(),
        target.display(),
        target.display()
    )
    .map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}

fn run_walk(
    args: &WalkArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, Failure> {
    let ws = load_checked(&args.workspace, err)?;
    let answers = walk::parse_answers(&args.answers)?;
    let done = walk::walk(&ws, &args.view, &answers)?;
    for (i, line) in done.lines.iter().enumerate() {
        writeln!(out, "{}. {line}", i + 1).map_err(|e| e.to_string())?;
    }
    for fork in &done.forks {
        writeln!(out, "fork {fork}").map_err(|e| e.to_string())?;
    }
    let (code, note) = match &done.end {
        walk::End::Final(name) => (ExitCode::SUCCESS, format!("reached \"{name}\"")),
        walk::End::NeedsAnswer(id) => (
            ExitCode::FAILURE,
            format!("stopped: `{id}` needs an answer; add --answers {id}=..."),
        ),
        walk::End::Stuck(id) => (ExitCode::FAILURE, format!("stopped: `{id}` leads nowhere")),
        walk::End::TooLong => (
            ExitCode::FAILURE,
            "stopped: the path is too long (a loop?)".into(),
        ),
    };
    if code == ExitCode::SUCCESS {
        writeln!(out, "{note}")
    } else {
        writeln!(err, "{note}")
    }
    .map_err(|e| e.to_string())?;
    Ok(code)
}

fn run_export(
    format: Format,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, Failure> {
    let mut output: Option<PathBuf> = None;
    let (kind, args) = match format {
        Format::Mermaid(a) => ("mermaid", a),
        Format::Plantuml(a) => ("plantuml", a),
        Format::Likec4(a) => ("likec4", a),
        Format::Diagram(a) => {
            output = a.output;
            (
                "evocaslab-atlas-diagram",
                ExportArgs {
                    workspace: a.workspace,
                    view: Some(a.view),
                },
            )
        }
    };
    let ws = load_checked(&args.workspace, err)?;
    let text = match kind {
        "mermaid" => export::mermaid(&ws, args.view.as_deref()),
        "plantuml" => export::plantuml(&ws, args.view.as_deref()),
        "likec4" => export::likec4(&ws, args.view.as_deref()),
        _ => export::diagram_model(&ws, args.view.as_deref().unwrap_or_default()).map(
            |(text, notes)| {
                if !notes.dropped_relations.is_empty() {
                    writeln!(
                        err,
                        "atlas: {} relation(s) not drawn (a frame and what it holds): {}",
                        notes.dropped_relations.len(),
                        notes.dropped_relations.join(", ")
                    )
                    .unwrap_or_default();
                }
                text
            },
        ),
    }
    .map_err(|e| e.to_string())?;
    match output {
        Some(path) => {
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        None => out.write_all(text.as_bytes()).map_err(|e| e.to_string())?,
    }
    Ok(ExitCode::SUCCESS)
}

/// Load the workspace and refuse to go on when it has errors (they are printed to `err`).
fn load_checked(dir: &Path, err: &mut dyn Write) -> Result<Workspace, Failure> {
    let (ws, mut problems) = load_ws(dir)?;
    problems.extend(validate::validate(&ws));
    if problems.iter().any(|f| f.severity == Severity::Error) {
        for f in &problems {
            writeln!(err, "{f}").unwrap_or_default();
        }
        return Err(
            "the workspace has errors; run `evocaslab-atlas validate` and fix them first"
                .to_owned()
                .into(),
        );
    }
    Ok(ws)
}

fn run_render(
    args: &RenderArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, Failure> {
    let ws = load_checked(&args.workspace, err)?;
    let format = match args.format {
        RenderFormat::Html => render::Format::Html,
        RenderFormat::Svg => render::Format::Svg,
    };
    let options = render::Options {
        lang: args.lang.clone(),
        title: args.title,
        interactive: args.interactive,
        wrap: args.wrap,
        id_prefix: args.id_prefix.clone(),
        links: args.links.clone(),
        theme: match args.theme {
            RenderTheme::Auto => evocaslab_atlas_diagram::flow::Theme::Auto,
            RenderTheme::Light => evocaslab_atlas_diagram::flow::Theme::Light,
            RenderTheme::Dark => evocaslab_atlas_diagram::flow::Theme::Dark,
        },
    };
    let (text, notes) = render::render_view_with(&ws, &args.view, format, &options)?;
    if !notes.dropped_relations.is_empty() {
        writeln!(
            err,
            "atlas: {} relation(s) not drawn (a frame and what it holds): {}",
            notes.dropped_relations.len(),
            notes.dropped_relations.join(", ")
        )
        .unwrap_or_default();
    }
    for warning in &notes.warnings {
        writeln!(err, "atlas: {warning}").unwrap_or_default();
    }
    match &args.output {
        Some(path) => {
            std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))?;
            writeln!(out, "{}", path.display()).map_err(|e| e.to_string())?;
        }
        None => out.write_all(text.as_bytes()).map_err(|e| e.to_string())?,
    }
    Ok(ExitCode::SUCCESS)
}

fn run_context_map(
    args: &ContextMapArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, Failure> {
    let ws = load_checked(&args.workspace, err)?;
    let Some(page) = &args.page else {
        for (name, body) in context::blocks(&ws) {
            writeln!(out, "## {name}\n\n{body}").map_err(|e| e.to_string())?;
        }
        return Ok(ExitCode::SUCCESS);
    };
    let text = std::fs::read_to_string(page).map_err(|e| Failure::input(page, &e))?;
    if args.write {
        let fresh = context::write_doc(&ws, &text)?;
        crate::save::replace(page, &fresh).map_err(|e| format!("{}: {e}", page.display()))?;
        writeln!(out, "{}", page.display()).map_err(|e| e.to_string())?;
        return Ok(ExitCode::SUCCESS);
    }
    let findings = context::check_doc(&ws, &page.display().to_string(), &text);
    report(
        &ws,
        "context-map",
        "page vs model",
        &findings,
        Mode::default(),
        out,
        err,
    )
}

fn run_failures(
    args: &ContextMapArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, Failure> {
    let ws = load_checked(&args.workspace, err)?;
    let Some(page) = &args.page else {
        write!(out, "{}", failures::table(&ws)).map_err(|e| e.to_string())?;
        return Ok(ExitCode::SUCCESS);
    };
    let text = std::fs::read_to_string(page).map_err(|e| Failure::input(page, &e))?;
    if args.write {
        let fresh = failures::write_doc(&ws, &text)?;
        crate::save::replace(page, &fresh).map_err(|e| format!("{}: {e}", page.display()))?;
        writeln!(out, "{}", page.display()).map_err(|e| e.to_string())?;
        return Ok(ExitCode::SUCCESS);
    }
    let findings = failures::check_doc(&ws, &page.display().to_string(), &text);
    report(
        &ws,
        "failures",
        "page vs model",
        &findings,
        Mode::default(),
        out,
        err,
    )
}

fn run_drift(args: &QueryArgs, ws: &Workspace, out: &mut dyn Write) -> Result<ExitCode, Failure> {
    let known: Vec<&str> = context::contexts(ws)
        .iter()
        .map(|c| c.value.id.as_str())
        .collect();
    if args.id != "all" && !known.contains(&args.id.as_str()) {
        return Err(format!(
            "`{}` is not a context; use `all` or one of: {}",
            args.id,
            known.join(", ")
        )
        .into());
    }
    require_inputs(args.repo_root.as_deref(), None)?;
    let root = args
        .repo_root
        .clone()
        .unwrap_or_else(|| find_repo_root(&args.workspace));
    let found = drift::scan(ws, &root);
    let text = if args.json {
        json_line(drift::to_json(&found, &args.id))
    } else {
        drift::to_text(&found, &args.id)
    };
    out.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    let bad = !drift::undeclared(&found, &args.id).is_empty();
    Ok(if args.strict && bad {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn run_query(
    args: &QueryArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, Failure> {
    let ws = load_checked(&args.workspace, err)?;
    let question = match args.question {
        QuestionArg::DependsOn => Question::DependsOn,
        QuestionArg::UsedBy => Question::UsedBy,
        QuestionArg::Impact => Question::Impact,
        QuestionArg::Drift => return run_drift(args, &ws, out),
        QuestionArg::Where => {
            let located = agent::locate(&ws, &args.id);
            let text = if args.json {
                json_line(located.to_json())
            } else {
                located.to_text()
            };
            out.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
            return Ok(ExitCode::SUCCESS);
        }
    };
    let answer = agent::query(&ws, question, &args.id)?;
    let text = if args.json {
        json_line(answer.to_json())
    } else {
        answer.to_text()
    };
    out.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(ExitCode::SUCCESS)
}

fn run_diff(
    args: &DiffArgs,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, Failure> {
    let old = diff::load_rev(&args.workspace, &args.rev_a)?;
    let new = diff::load_rev(&args.workspace, &args.rev_b)?;
    let result = diff::diff(&old, &new);
    let text = if args.json {
        json_line(result.to_json(&args.rev_a, &args.rev_b))
    } else {
        result.to_text(&args.rev_a, &args.rev_b)
    };
    out.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
    if let Some(dir) = &args.render {
        for path in diff::render_views(&new, &result.changed_views, dir)? {
            writeln!(err, "atlas: wrote {}", path.display()).map_err(|e| e.to_string())?;
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// One `--json` output line: the object with [`JSON_SCHEMA_VERSION`] added as `schema_version`.
fn json_line(mut value: serde_json::Value) -> String {
    if let Some(map) = value.as_object_mut() {
        map.insert(
            "schema_version".to_owned(),
            serde_json::Value::from(JSON_SCHEMA_VERSION),
        );
    }
    format!("{value}\n")
}

fn load_ws(dir: &Path) -> Result<(Workspace, Vec<Finding>), Failure> {
    Ok(load::load(dir)?)
}

/// Refuse to judge when a repo root or units manifest named on the command line cannot be read: without it the
/// checks would report findings, or nothing, about a place that is not there.
fn require_inputs(repo_root: Option<&Path>, services: Option<&Path>) -> Result<(), Failure> {
    if let Some(root) = repo_root {
        std::fs::read_dir(root).map_err(|e| Failure::input(root, &e))?;
    }
    if let Some(file) = services {
        std::fs::read_to_string(file).map_err(|e| Failure::input(file, &e))?;
    }
    Ok(())
}

fn find_repo_root(workspace: &Path) -> PathBuf {
    let start = workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_path_buf());
    start
        .ancestors()
        .find(|p| p.join(".git").exists())
        .map_or_else(|| start.clone(), Path::to_path_buf)
}

/// How a check reports and when it fails.
#[derive(Debug, Clone, Copy, Default)]
struct Mode {
    strict: bool,
    json: bool,
}

impl CheckArgs {
    fn mode(&self) -> Mode {
        Mode {
            strict: self.strict,
            json: self.json,
        }
    }
}

/// Load for a check command. With `--json` a missing, unreadable or invalid `atlas.yaml` is a diagnostic too; the
/// inner `Err` is then the exit code to return.
fn load_reported(
    args: &CheckArgs,
    what: &str,
    out: &mut dyn Write,
) -> Result<Result<(Workspace, Vec<Finding>), ExitCode>, Failure> {
    match load::load(&args.workspace) {
        Ok(loaded) => Ok(Ok(loaded)),
        Err(e) if args.json => {
            let finding = Finding::error(Code::ManifestUnreadable, load::MANIFEST, e.to_string())
                .with_parser_line();
            let text = diagnostics_line(what, None, &[finding], false);
            out.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
            Ok(Err(Failure::from(e).code()))
        }
        Err(e) => Err(e.into()),
    }
}

fn count(findings: &[Finding], severity: Severity) -> usize {
    findings.iter().filter(|f| f.severity == severity).count()
}

/// The `--json` line of `validate`, `check-tags` and `check`.
fn diagnostics_line(what: &str, workspace: Option<&str>, findings: &[Finding], ok: bool) -> String {
    let diagnostics: Vec<serde_json::Value> = findings
        .iter()
        .map(|f| {
            serde_json::json!({
                "severity": f.severity.to_string(),
                "code": f.code.as_str(),
                "file": f.file,
                "line": f.line,
                "message": f.message,
                "fix": f.code.fix(),
            })
        })
        .collect();
    json_line(serde_json::json!({
        "command": what,
        "ok": ok,
        "workspace": workspace,
        "summary": {
            "errors": count(findings, Severity::Error),
            "warnings": count(findings, Severity::Warning),
            "notes": count(findings, Severity::Note),
        },
        "diagnostics": diagnostics,
    }))
}

fn report(
    ws: &Workspace,
    what: &str,
    summary: &str,
    findings: &[Finding],
    mode: Mode,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<ExitCode, Failure> {
    let (errors, warnings, notes) = (
        count(findings, Severity::Error),
        count(findings, Severity::Warning),
        count(findings, Severity::Note),
    );
    let failed = errors > 0 || (mode.strict && warnings > 0);
    let code = if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    };
    let workspace = &ws.manifest.value.workspace;
    if mode.json {
        let text = diagnostics_line(what, Some(workspace), findings, !failed);
        out.write_all(text.as_bytes()).map_err(|e| e.to_string())?;
        return Ok(code);
    }
    for f in findings {
        writeln!(err, "{f}").map_err(|e| e.to_string())?;
    }
    let verdict = if failed { "FAILED" } else { "ok" };
    let notes = if notes > 0 {
        format!(", {notes} notes")
    } else {
        String::new()
    };
    writeln!(
        out,
        "atlas {what} {verdict}: workspace {workspace}: {summary}; {errors} errors, {warnings} warnings{notes}"
    )
    .map_err(|e| e.to_string())?;
    Ok(code)
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;
    use std::process::Command;

    use super::tracked_files;

    /// `git <args>` in `dir`, outside any calling hook's `GIT_*` variables.
    fn git(dir: &std::path::Path, args: &[&str]) {
        let ok = Command::new("git")
            .env_remove("GIT_DIR")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_WORK_TREE")
            .args(["-c", "core.fsmonitor=false"])
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }

    /// A checkout whose own `.git/config` names a `core.fsmonitor` command that leaves `ran` behind when it runs.
    #[test]
    fn tracked_files_runs_no_command_from_the_checkouts_config() {
        let repo = tempfile::tempdir().unwrap();
        let ran = repo.path().join("ran");
        git(repo.path(), &["init", "-q"]);
        std::fs::write(repo.path().join("main.rs"), "fn main() {}\n").unwrap();
        git(repo.path(), &["add", "main.rs"]);
        git(repo.path(), &["commit", "-q", "-m", "m"]);
        let hook = repo.path().join("hook.sh");
        std::fs::write(&hook, format!("#!/bin/sh\ntouch {}\n", ran.display())).unwrap();
        std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
        git(
            repo.path(),
            &["config", "core.fsmonitor", &hook.display().to_string()],
        );

        let files = tracked_files(repo.path()).unwrap();
        assert!(files.iter().any(|f| f == "main.rs"), "{files:?}");
        assert!(!ran.exists(), "the checkout's core.fsmonitor command ran");
    }
}
