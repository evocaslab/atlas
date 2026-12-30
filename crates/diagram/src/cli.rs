//! The command-line interface behind the `evocaslab-atlas-diagram` binary: `validate`, `views`, `render`, `serve`,
//! `share` and the rest. [`main`] parses the arguments and runs one. Behind the `cli` feature.
//!
//! Exit codes: 0 clean, 1 model problems or a failed render, 2 bad arguments.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use crate::behavior::{self, Behavior};
use crate::model::FULL_VIEW;
use crate::{RenderError, fold, html, layout, pdf, plantuml, schema, select, serve, svg, validate};
use crate::{edits, merge};
use clap::{Args, Parser, Subcommand, ValueEnum};

use crate::share;

/// Render an information model as SVG, one-file HTML or A3 PDF.
#[derive(Debug, Parser)]
#[command(name = "evocaslab-atlas-diagram", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Check the model, including the source rule; print each problem with a fix hint.
    Validate(ValidateArgs),
    /// List the audience views.
    Views(ModelArg),
    /// Write the diagram.
    Render(RenderArgs),
    /// Serve the interactive page on 127.0.0.1: it re-renders on every load and saves edits and YAML back to the files.
    Serve(ServeArgs),
    /// Share the page read-only: render it once and serve only that page (loopback by default; optionally through `tailscale serve`).
    Share(ShareArgs),
    /// Compare two models (or a model with its version at a git revision): added, removed and changed boxes and lines.
    /// Exit 1 when `--format text` finds a difference.
    Diff(DiffArgs),
    /// Put an old `<model>.edits.json` into the YAML as line patches (validated, atomic); the JSON is kept as `.bak` until the next successful render.
    MergeEdits {
        /// The YAML model file.
        model: PathBuf,
    },
    /// Print the JSON Schema of the model file (generated from the model types; for editors, `validate` stays the authority).
    Schema {
        /// Output file (stdout without it).
        #[arg(long, short)]
        out: Option<PathBuf>,
        /// The schema of a behaviour file (flowchart, state, sequence) instead of an information model.
        #[arg(long)]
        behavior: bool,
    },
}

#[derive(Debug, Args)]
struct ValidateArgs {
    #[command(flatten)]
    input: ModelArg,
    /// Print the colour chosen for each `color: auto` source, to write into the model and keep.
    #[arg(long)]
    write_colours: bool,
}

#[derive(Debug, Args)]
struct ModelArg {
    /// The YAML model file.
    model: PathBuf,
    /// Edits file; default `<model>.edits.json` next to the model when it exists.
    #[arg(long)]
    edits: Option<PathBuf>,
    /// Ignore the edits file.
    #[arg(long)]
    no_edits: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    Svg,
    Html,
    Pdf,
    Puml,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum DocumentsArg {
    All,
    Marked,
    None,
}

impl From<DocumentsArg> for html::Documents {
    fn from(d: DocumentsArg) -> Self {
        match d {
            DocumentsArg::All => Self::All,
            DocumentsArg::Marked => Self::Marked,
            DocumentsArg::None => Self::None,
        }
    }
}

#[derive(Debug, Args)]
struct ServeArgs {
    /// The YAML model file.
    model: PathBuf,
    /// Audience view (see `views`).
    #[arg(long, default_value = FULL_VIEW)]
    view: String,
    /// Document contents in the page: `all`, `marked` or `none`.
    #[arg(long, value_enum, default_value = "all")]
    documents: DocumentsArg,
    /// Leave out a container, box, source or tag (repeat the flag or separate by commas).
    #[arg(long, value_delimiter = ',')]
    hide: Vec<String>,
    /// Fold a container into one box (repeat the flag or separate by commas), e.g. `--fold people`.
    #[arg(long, value_delimiter = ',')]
    fold: Vec<String>,
    /// Port; 0 picks a free one.
    #[arg(long, default_value_t = 0)]
    port: u16,
    /// Open the address in the default browser.
    #[arg(long)]
    open: bool,
}

#[derive(Debug, Args)]
struct ShareArgs {
    /// The YAML model file.
    model: PathBuf,
    /// Audience view (see `views`).
    #[arg(long, default_value = FULL_VIEW)]
    view: String,
    /// Document contents in the page: `all`, `marked` or `none`.
    #[arg(long, value_enum, default_value = "all")]
    documents: DocumentsArg,
    /// Leave out a container, box, source or tag (repeat the flag or separate by commas).
    #[arg(long, value_delimiter = ',')]
    hide: Vec<String>,
    /// Fold a container into one box (repeat the flag or separate by commas).
    #[arg(long, value_delimiter = ',')]
    fold: Vec<String>,
    /// Port; 0 picks a free one.
    #[arg(long, default_value_t = 0)]
    port: u16,
    /// Address to bind. `0.0.0.0` makes the page readable by the whole network over plain HTTP.
    #[arg(long, default_value = "127.0.0.1")]
    bind: std::net::IpAddr,
    /// Publish the page to your tailnet with `tailscale serve` (https, port 8443) and switch it off on exit.
    #[arg(long)]
    tailscale: bool,
    /// Stop after this many minutes (0: no limit).
    #[arg(long = "for", default_value_t = 15)]
    minutes: u64,
}

#[derive(Debug, Args)]
struct RenderArgs {
    /// The YAML model file.
    model: PathBuf,
    /// Audience view (see `views`).
    #[arg(long, default_value = FULL_VIEW)]
    view: String,
    /// Output format.
    #[arg(long, value_enum, default_value = "svg")]
    format: Format,
    /// Output file (SVG, HTML and `PlantUML` go to stdout without it; PDF needs it).
    #[arg(long, short)]
    out: Option<PathBuf>,
    /// Document contents in the HTML page: `all`, `marked` (skip what has `export: false`) or `none`.
    #[arg(long, value_enum, default_value = "all")]
    documents: DocumentsArg,
    /// Language of a flowchart, state or sequence file's content (`en`, `en-GB`); a text without that translation
    /// falls back to the file's `lang:`.
    #[arg(long)]
    lang: Option<String>,
    /// Leave out a container, box, source or tag (repeat the flag or separate by commas), e.g. `--hide bot`.
    #[arg(long, value_delimiter = ',')]
    hide: Vec<String>,
    /// Fold a container into one box (repeat the flag or separate by commas), e.g. `--fold people`.
    #[arg(long, value_delimiter = ',')]
    fold: Vec<String>,
    /// Edits file from the page's edit mode; default `<model>.edits.json` next to the model when it exists.
    #[arg(long)]
    edits: Option<PathBuf>,
    /// Ignore the edits file.
    #[arg(long)]
    no_edits: bool,
    /// The Chrome binary for PDF.
    #[arg(long, default_value = "google-chrome")]
    chrome: String,
    /// `columns` (roles side by side), `bands` (roles stacked top to bottom, about 760 px wide, for a phone) or
    /// `layers` (layers left to right by the longest path, for long chains) or `by-group` (each top-level container as
    /// one frame, left to right by its lines). Default: the model's `orientation:`, else `columns`.
    #[arg(long, value_enum)]
    orientation: Option<OrientationArg>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum DiffFormat {
    Svg,
    Html,
    Text,
}

#[derive(Debug, Args)]
struct DiffArgs {
    /// `OLD NEW`, or just the model file with `--git-rev` (then the old side is `git show REV:FILE`).
    #[arg(required = true, num_args = 1..=2)]
    files: Vec<PathBuf>,
    /// Compare the working file with its version at this git revision.
    #[arg(long)]
    git_rev: Option<String>,
    /// Audience view (see `views`).
    #[arg(long, default_value = FULL_VIEW)]
    view: String,
    /// Output format.
    #[arg(long, value_enum, default_value = "text")]
    format: DiffFormat,
    /// Output file (stdout without it).
    #[arg(long, short)]
    out: Option<PathBuf>,
    /// Leave out a container, box, source or tag on both sides (repeat the flag or separate by commas).
    #[arg(long, value_delimiter = ',')]
    hide: Vec<String>,
    /// Fold a container into one box on both sides (repeat the flag or separate by commas).
    #[arg(long, value_delimiter = ',')]
    fold: Vec<String>,
    /// `columns` (roles side by side), `bands` (roles stacked top to bottom), `layers` (longest-path layers) or
    /// `by-group` (one frame per top-level container). Default: the new model's `orientation:`, else `columns`.
    #[arg(long, value_enum)]
    orientation: Option<OrientationArg>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum OrientationArg {
    Columns,
    Bands,
    Layers,
    ByGroup,
}

impl From<OrientationArg> for layout::Orientation {
    fn from(o: OrientationArg) -> Self {
        match o {
            OrientationArg::Columns => Self::Columns,
            OrientationArg::Bands => Self::Bands,
            OrientationArg::Layers => Self::Layers,
            OrientationArg::ByGroup => Self::ByGroup,
        }
    }
}

/// Parse the process arguments, run the command and return its exit code (the whole `evocaslab-atlas-diagram`
/// binary).
pub fn main() -> ExitCode {
    // The page re-lays itself out with this module (`just wasm-build` rebuilds it).
    html::set_wasm(html::ENGINE_WASM);
    let cli = Cli::parse();
    match run(cli.command) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            let mut err = std::io::stderr().lock();
            writeln!(err, "evocaslab-atlas-diagram: {e}").unwrap_or_default();
            if let RenderError::Invalid(problems) = &e {
                for p in problems {
                    writeln!(err, "  {p}").unwrap_or_default();
                }
            }
            ExitCode::FAILURE
        }
    }
}

fn validate_cmd(args: &ValidateArgs) -> Result<(), RenderError> {
    let a = &args.input;
    if let Some(b) = Behavior::load_if_behavior(&a.model, None)? {
        let problems = behavior::validate(&b);
        if !problems.is_empty() {
            return Err(RenderError::Parse(problems.join("; ")));
        }
        say(&format!(
            "ok: {:?} {}, languages [{}], {} nodes, {} edges, {} participants, {} steps",
            b.kind,
            b.title,
            b.languages().join(", "),
            b.nodes.len(),
            b.edges.len(),
            b.participants.len(),
            b.steps.len()
        ));
        return Ok(());
    }
    let model = edits::load_model(&a.model, a.edits.as_ref(), a.no_edits)?;
    let problems = validate::validate(&model);
    if !problems.is_empty() {
        return Err(RenderError::Invalid(problems));
    }
    // Manual offsets that do not fit are warnings, not errors: the box takes the nearest free place.
    let full = layout::layout_in(
        &model,
        FULL_VIEW,
        layout::Density::Normal,
        layout::Orientation::Columns,
    )?;
    warn(&full.warnings);
    // Colours are judged on the picture a reader sees first.
    let start = model.start_orientation();
    if start == layout::Orientation::Columns {
        warn_colours(&model, &full);
    } else {
        let shown = layout::layout_in(&model, FULL_VIEW, layout::Density::Normal, start)?;
        warn_colours(&model, &shown);
    }
    say(&format!(
        "ok: {} divisions, {} nodes, {} edges",
        model.divisions.len(),
        model.nodes.len(),
        model.edges.len()
    ));
    if args.write_colours {
        for d in &model.divisions {
            if model.auto_colours.contains(&d.id) {
                say(&format!("{}: \"{}\"", d.id, d.color));
            }
        }
    }
    Ok(())
}

fn run(command: Command) -> Result<(), RenderError> {
    match command {
        Command::Validate(a) => validate_cmd(&a),
        Command::Views(a) => {
            let model = edits::load_model(&a.model, a.edits.as_ref(), a.no_edits)?;
            say(&format!("{FULL_VIEW}\tevery node"));
            for v in &model.views {
                say(&format!("{}\t{}", v.id, v.label));
            }
            Ok(())
        }
        Command::Render(a) => render(&a),
        Command::Diff(a) => diff_cmd(&a),
        Command::MergeEdits { model } => {
            if merge::merge_legacy(&model)? {
                say(
                    "merged: the edits are in the YAML; the old file is kept as .edits.json.bak until the next successful render",
                );
            } else {
                say("nothing to merge: no .edits.json next to the model");
            }
            Ok(())
        }
        Command::Schema { out, behavior } => {
            let text = if behavior {
                schema::behavior_json()
            } else {
                schema::json()
            };
            match out {
                Some(path) => std::fs::write(&path, text)
                    .map_err(|e| RenderError::Io(path.display().to_string(), e)),
                None => std::io::stdout()
                    .lock()
                    .write_all(text.as_bytes())
                    .map_err(|e| RenderError::Io("stdout".to_owned(), e)),
            }
        }
        Command::Share(a) => share_cmd(a),
        Command::Serve(a) => {
            let opts = serve::Options {
                model: a.model,
                view: a.view,
                hide: a.hide,
                fold: a.fold,
                documents: a.documents.into(),
                port: a.port,
            };
            let open = a.open;
            serve::serve(&opts, &|url| {
                say(url);
                if open {
                    open_browser(url);
                }
            })
        }
    }
}

fn share_cmd(a: ShareArgs) -> Result<(), RenderError> {
    if a.tailscale && !a.bind.is_loopback() {
        return Err(RenderError::Parse(
            "--tailscale serves from loopback; drop --bind".to_owned(),
        ));
    }
    let page = share::render_page(&share::Options {
        model: a.model,
        view: a.view,
        hide: a.hide,
        fold: a.fold,
        documents: a.documents.into(),
    })?;
    let listener = share::bind(a.bind, a.port)?;
    let port = listener
        .local_addr()
        .map_err(|e| RenderError::Io("local address".to_owned(), e))?
        .port();
    let tailscale = if a.tailscale {
        Some(share::Tailscale::start(port)?)
    } else {
        None
    };
    say(&format!("http://127.0.0.1:{port}/"));
    if a.bind.is_unspecified() {
        writeln!(
            std::io::stderr().lock(),
            "evocaslab-atlas-diagram: warning: bound to every network interface over plain HTTP: anyone who can reach this machine can read the page"
        )
        .unwrap_or_default();
        for ip in share::host_addresses() {
            say(&format!("http://{ip}:{port}/"));
        }
    } else if !a.bind.is_loopback() {
        say(&format!("http://{}:{port}/", a.bind));
    }
    if let Some((_, url)) = &tailscale {
        say(url);
    }
    let until = (a.minutes > 0).then(|| {
        say(&format!("stops by itself in {} min", a.minutes));
        std::time::Instant::now() + std::time::Duration::from_secs(a.minutes * 60)
    });
    share::run(
        &listener,
        &page,
        until,
        &std::sync::atomic::AtomicBool::new(false),
    )?;
    say("stopped");
    if tailscale.is_some() {
        drop(tailscale);
        say("tailscale serve switched off");
    }
    Ok(())
}

/// Layout warnings (manual offsets that could not be applied as written), one line each on stderr.
fn warn(warnings: &[String]) {
    let mut err = std::io::stderr().lock();
    for w in warnings {
        writeln!(err, "evocaslab-atlas-diagram: warning: {w}").unwrap_or_default();
    }
}

/// Sources whose lines meet in look-alike colours, one line each on stderr.
fn warn_colours(model: &crate::model::Model, placed: &layout::Layout) {
    let mut err = std::io::stderr().lock();
    for clash in layout::colour_clashes(model, placed) {
        let level = match clash.level {
            layout::ClashLevel::Warning => "warning",
            layout::ClashLevel::Note => "note",
        };
        writeln!(err, "evocaslab-atlas-diagram: {level}: {clash}").unwrap_or_default();
    }
}

fn render(a: &RenderArgs) -> Result<(), RenderError> {
    if let Some(b) = Behavior::load_if_behavior(&a.model, a.lang.as_deref())? {
        if a.format != Format::Svg {
            return Err(RenderError::Parse(
                "a flowchart, state or sequence file renders to SVG only (`--format svg`)"
                    .to_owned(),
            ));
        }
        let text = behavior::render_svg(&b)?;
        return match &a.out {
            Some(path) => std::fs::write(path, text)
                .map_err(|e| RenderError::Io(path.display().to_string(), e)),
            None => std::io::stdout()
                .lock()
                .write_all(text.as_bytes())
                .map_err(|e| RenderError::Io("stdout".to_owned(), e)),
        };
    }
    let model = edits::load_model(&a.model, a.edits.as_ref(), a.no_edits)?;
    let problems = validate::validate(&model);
    if !problems.is_empty() {
        return Err(RenderError::Invalid(problems));
    }
    let model = select::hide(&model, &a.hide)?;
    let model = fold::fold(&model, &a.fold)?;
    let placed = layout::layout_in(
        &model,
        &a.view,
        layout::Density::Normal,
        a.orientation
            .map_or_else(|| model.start_orientation(), Into::into),
    )?;
    warn(&placed.warnings);
    warn_colours(&model, &placed);
    let svg_text = svg::render(&placed);
    let (text, out) = match a.format {
        Format::Svg => (svg_text, a.out.as_ref()),
        Format::Html => (
            html::page(&model, &placed, &svg_text, a.documents.into()),
            a.out.as_ref(),
        ),
        Format::Puml => (plantuml::render(&model, &a.view)?, a.out.as_ref()),
        Format::Pdf => {
            let out = a.out.as_ref().ok_or_else(|| {
                RenderError::Chrome("`--out FILE.pdf` is required for pdf".to_owned())
            })?;
            return pdf::print(&a.chrome, &html::print_page(&placed, &svg_text), out);
        }
    };
    let written = match out {
        Some(path) => {
            std::fs::write(path, text).map_err(|e| RenderError::Io(path.display().to_string(), e))
        }
        None => std::io::stdout()
            .lock()
            .write_all(text.as_bytes())
            .map_err(|e| RenderError::Io("stdout".to_owned(), e)),
    };
    if written.is_ok() {
        merge::clear_backup(&a.model);
    }
    written
}

fn diff_cmd(a: &DiffArgs) -> Result<(), RenderError> {
    let (old, new) = match (&a.git_rev, a.files.as_slice()) {
        (Some(rev), [file]) => (
            crate::diff::load_at_rev(rev, file)?,
            crate::model::Model::load(file)?,
        ),
        (None, [old, new]) => (
            crate::model::Model::load(old)?,
            crate::model::Model::load(new)?,
        ),
        _ => {
            return Err(RenderError::Parse(
                "use `diff OLD NEW`, or `diff --git-rev REV FILE`".to_owned(),
            ));
        }
    };
    let (old, new) = crate::diff::narrow(&old, &new, &a.hide, &a.fold)?;
    let orientation = a
        .orientation
        .map_or_else(|| new.start_orientation(), Into::into);
    let (model, placed, d) = crate::diff::layout_marked(&old, &new, &a.view, orientation)?;
    let text = match a.format {
        DiffFormat::Text => d.text(),
        DiffFormat::Svg => svg::render(&placed),
        DiffFormat::Html => {
            let svg_text = svg::render(&placed);
            html::page(&model, &placed, &svg_text, html::Documents::All)
        }
    };
    match &a.out {
        Some(path) => std::fs::write(path, text)
            .map_err(|e| RenderError::Io(path.display().to_string(), e))?,
        None => std::io::stdout()
            .lock()
            .write_all(text.as_bytes())
            .map_err(|e| RenderError::Io("stdout".to_owned(), e))?,
    }
    if matches!(a.format, DiffFormat::Text) && !d.is_empty() {
        return Err(RenderError::Different(d.count()));
    }
    Ok(())
}

/// Best effort: the desktop's opener; the address is printed anyway.
fn open_browser(url: &str) {
    for opener in ["xdg-open", "open"] {
        // omma:ignore rust-command-dynamic opener is one of the two literal desktop openers above, never input
        if std::process::Command::new(opener)
            .arg(url)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .is_ok()
        {
            return;
        }
    }
}

fn say(line: &str) {
    writeln!(std::io::stdout().lock(), "{line}").unwrap_or_default();
}
