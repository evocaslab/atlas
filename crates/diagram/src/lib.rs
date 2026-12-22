//! `evocaslab-atlas-diagram`: a thin, deterministic diagram renderer for information models with a data-bus look.
//!
//! A YAML [`model::Model`] is checked by [`validate::validate`] (the source rule), laid out by [`layout::layout`] in
//! pinned columns with one coloured trunk per source, and written as SVG ([`svg::render`]), one self-contained HTML
//! page ([`html::page`]) or an A3 landscape PDF ([`pdf::print`]). Same input, byte-identical output.

pub mod behavior;
pub mod bridge;
#[cfg(feature = "cli")]
pub mod cli;
pub mod colour;
pub mod diff;
pub mod edits;
pub mod flow;
pub mod flow_page;
pub mod fold;
pub mod html;
pub mod icons;
pub mod interactive;
pub mod layout;
pub mod merge;
pub mod metrics;
pub mod model;
pub mod patch;
pub mod pdf;
pub mod plantuml;
#[cfg(feature = "schema")]
pub mod schema;
pub mod select;
pub mod serve;
#[cfg(feature = "cli")]
mod share;
pub mod svg;
pub mod timeline;
pub mod validate;
pub mod yaml;

/// Errors of loading and rendering.
#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    /// The model text is not valid.
    #[error("model: {0}")]
    Parse(String),
    /// A file could not be read or written.
    #[error("{0}: {1}")]
    Io(String, #[source] std::io::Error),
    /// `--view` names an undefined view.
    #[error("unknown view `{0}`; list them with `evocaslab-atlas-diagram views <model>`")]
    UnknownView(String),
    /// `--hide` names something that is not a group, node, source or tag.
    #[error("nothing to hide called `{0}`; use a group, node or source id, or a tag")]
    UnknownHide(String),
    /// `--fold` names something that is not a container.
    #[error("nothing to fold called `{0}`; use a container id")]
    UnknownFold(String),
    /// The edits file is not valid.
    #[error("edits: {0}")]
    Edits(String),
    /// A structural edit could not be applied to the YAML text.
    #[error("patch: {0}")]
    Patch(String),
    /// The model has validation problems.
    #[error("{} problem(s) in the model", .0.len())]
    Invalid(Vec<validate::Problem>),
    /// `diff --format text`: the two models differ (the list was printed).
    #[error("{0} difference(s)")]
    Different(usize),
    /// Chrome failed.
    #[error("chrome: {0}")]
    Chrome(String),
}

/// Validate, lay out and write SVG in one step.
///
/// # Errors
///
/// Returns [`RenderError::Invalid`] with the problems, or [`RenderError::UnknownView`].
pub fn render_svg(model: &model::Model, view: &str) -> Result<String, RenderError> {
    let problems = validate::validate(model);
    if !problems.is_empty() {
        return Err(RenderError::Invalid(problems));
    }
    Ok(svg::render(&layout::layout(model, view)?))
}
