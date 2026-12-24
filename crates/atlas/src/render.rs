//! Draw one view with `evocaslab-atlas-diagram` in one call: export it as an `evocaslab-atlas-diagram` model, check it, lay it out in the layers
//! orientation (a C4 view is a containment graph, not a data flow) and write SVG or the interactive page.

use evocaslab_atlas_diagram::html::{self, Documents};
use evocaslab_atlas_diagram::layout::{self, Density, Orientation};
use evocaslab_atlas_diagram::model::{FULL_VIEW, Model};

use crate::export::{self, DiagramNotes};
use crate::load::Workspace;
use crate::model::Wrap;

/// What to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// A static picture.
    Svg,
    /// The one-file interactive page (search, fold, trace, table view).
    Html,
}

/// The view drawn as text, with the export notes (relations that could not be drawn).
///
/// # Errors
///
/// A message naming the view and the cause (export, model, layout error).
pub fn render_view(
    ws: &Workspace,
    view: &str,
    format: Format,
) -> Result<(String, DiagramNotes), String> {
    render_view_with(ws, view, format, &Options::default())
}

/// What else can be asked of a render.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Draw the texts in this language where the files give one (`labels: {uk: "..."}`); else the default text.
    pub lang: Option<String>,
    /// Draw the view title as a heading (flowcharts draw none by default).
    pub title: bool,
    /// Colours of a drawing: follow the reader's light or dark setting (default), or fix one.
    pub theme: evocaslab_atlas_diagram::flow::Theme,
    /// Flowcharts: embed the hover-highlight and step-through script and style in the SVG.
    pub interactive: bool,
    /// Cut a long chain into rows; overrides the view's `wrap`.
    pub wrap: Option<Wrap>,
    /// SVG only: mark the picture for a page that holds several (see [`crate::embed`]); an empty text means the
    /// view id.
    pub id_prefix: Option<String>,
    /// SVG with an `id_prefix` only: a box is a link to the target of its element's first link of this kind.
    pub links: Option<String>,
}

/// The most steps per row tried for a target shape.
const MOST_PER_ROW: u32 = 40;

/// The `wrap` of the diagram model that brings the picture closest to `width:height`; `None` is one row.
fn fit(model: &Model, shape: (u32, u32)) -> Result<Option<u32>, String> {
    let mut trial = model.clone();
    closest(model.nodes.len(), shape, |wrap| {
        trial.wrap = wrap;
        let placed = layout::layout_in(&trial, FULL_VIEW, Density::Normal, Orientation::Layers)
            .map_err(|e| e.to_string())?;
        Ok((placed.width, placed.height))
    })
}

/// The steps per row of a flowchart or state view asked to wrap as `wrap`.
fn flow_wrap(
    chart: &evocaslab_atlas_diagram::flow::FlowChart,
    wrap: Option<Wrap>,
) -> Result<Option<u32>, String> {
    Ok(match wrap {
        None | Some(Wrap::Off) => None,
        Some(Wrap::Steps(steps)) => Some(steps),
        Some(Wrap::Shape(w, h)) => {
            let mut trial = chart.clone();
            closest(chart.nodes.len(), (w, h), |wrap| {
                trial.wrap = wrap;
                Ok(evocaslab_atlas_diagram::flow::size(&trial))
            })?
        }
    })
}

/// What to say when `chart` should be cut into rows and cannot be.
fn uncut_note(chart: &evocaslab_atlas_diagram::flow::FlowChart) -> Option<String> {
    evocaslab_atlas_diagram::flow::cannot_wrap(chart).then(|| {
        "wrap: no place to cut the chart into rows (it needs a single arrow between two steps, and \
         no lanes)"
            .to_owned()
    })
}

/// The `wrap`, up to `boxes`, whose `size` is closest to `width:height`.
fn closest(
    boxes: usize,
    (width, height): (u32, u32),
    mut size: impl FnMut(Option<u32>) -> Result<(i32, i32), String>,
) -> Result<Option<u32>, String> {
    let boxes = u32::try_from(boxes).unwrap_or(MOST_PER_ROW);
    // How far from the target, as a ratio of at least 1000; ties go to the longer row.
    let mut best: Option<(u128, Option<u32>)> = None;
    for wrap in std::iter::once(None).chain((1..=boxes.min(MOST_PER_ROW)).rev().map(Some)) {
        let (w, h) = size(wrap)?;
        let got = u128::from(w.unsigned_abs()) * u128::from(height);
        let want = u128::from(h.unsigned_abs()) * u128::from(width);
        let off = got.max(want) * 1000 / got.min(want).max(1);
        if best.is_none_or(|(least, _)| off < least) {
            best = Some((off, wrap));
        }
    }
    Ok(best.and_then(|(_, wrap)| wrap))
}

/// [`render_view`] with options. A flowchart view (see `export::is_flow`) is drawn by `evocaslab_atlas_diagram::flow`: shapes by
/// tag, no icons, legend or subtitle, the view direction honoured; every other view as before.
///
/// # Errors
///
/// A message naming the view and the cause (export, model, layout error).
pub fn render_view_with(
    ws: &Workspace,
    view: &str,
    format: Format,
    options: &Options,
) -> Result<(String, DiagramNotes), String> {
    let fail = |e: &dyn std::fmt::Display| format!("view {view}: {e}");
    let prefix = options
        .id_prefix
        .as_deref()
        .map(|asked| crate::embed::prefix(asked, view))
        .transpose()
        .map_err(|e| fail(&e))?;
    if options.links.is_some() && prefix.is_none() {
        return Err(fail(&"links need an id prefix"));
    }
    let targets = options
        .links
        .as_deref()
        .map(|kind| crate::embed::targets(ws, kind))
        .transpose()
        .map_err(|e| fail(&e))?
        .unwrap_or_default();
    let marked = |svg: String| match prefix {
        Some(p) => crate::embed::link(&crate::embed::mark(&svg, ws, view, p), p, &targets),
        None => svg,
    };
    let page_has_no_marks = (format == Format::Html && prefix.is_some())
        .then(|| "an id prefix marks an SVG; the HTML page is a document of its own".to_owned());
    let wrap = options.wrap.or_else(|| {
        ws.views
            .iter()
            .find(|v| v.value.id == view)
            .and_then(|v| v.value.wrap)
    });
    if let Some(mut chart) = crate::timeline::chart(ws, view, options.lang.as_deref())? {
        chart.theme = options.theme;
        let svg = evocaslab_atlas_diagram::timeline::render(&chart);
        let out = match format {
            Format::Svg => marked(svg),
            Format::Html => crate::timeline::page(&chart.title, &svg),
        };
        let mut notes = DiagramNotes::default();
        notes.warnings.extend(page_has_no_marks);
        return Ok((out, notes));
    }
    if export::is_flow(ws, view) {
        let mut chart = export::flow_chart(ws, view, options.lang.as_deref(), options.title)
            .map_err(|e| fail(&e))?;
        chart.theme = options.theme;
        chart.interactive = options.interactive;
        // The anchors need the per-box hooks, with or without the script.
        chart.marks |= prefix.is_some();
        chart.wrap = flow_wrap(&chart, wrap).map_err(|e| fail(&e))?;
        let out = match format {
            Format::Svg => marked(evocaslab_atlas_diagram::flow::render(&chart)),
            // The page folds lanes and lights paths; the static SVG above stays as it was.
            Format::Html => {
                html::set_wasm(html::ENGINE_WASM);
                evocaslab_atlas_diagram::flow_page::page(&chart, view)
            }
        };
        let mut notes = DiagramNotes::default();
        notes.warnings.extend(page_has_no_marks);
        notes.warnings.extend(uncut_note(&chart));
        return Ok((out, notes));
    }
    let (text, mut notes) =
        export::diagram_model_in(ws, view, options.lang.as_deref()).map_err(|e| fail(&e))?;
    let mut model = Model::parse(&text).map_err(|e| fail(&e))?;
    let problems = evocaslab_atlas_diagram::validate::validate(&model);
    if !problems.is_empty() {
        return Err(format!("view {view}: {problems:?}"));
    }
    model.wrap = match wrap {
        None => model.wrap,
        Some(Wrap::Off) => None,
        Some(Wrap::Steps(steps)) => Some(steps),
        Some(Wrap::Shape(w, h)) => fit(&model, (w, h)).map_err(|e| fail(&e))?,
    };
    let placed = layout::layout_in(&model, FULL_VIEW, Density::Normal, Orientation::Layers)
        .map_err(|e| fail(&e))?;
    // The interactive page has light chrome of its own, so its picture stays light; a plain SVG follows the theme.
    let svg = evocaslab_atlas_diagram::svg::render(&placed);
    let is_context = ws
        .views
        .iter()
        .any(|v| v.value.id == view && v.value.style == Some(crate::model::ViewStyle::Context));
    let out = match format {
        Format::Svg => {
            let svg = evocaslab_atlas_diagram::svg::render_themed(&placed, options.theme);
            // The same highlight script as a flow's, on the C4 markup; the picture is complete without it.
            let svg = marked(svg);
            if options.interactive {
                evocaslab_atlas_diagram::interactive::embed(&svg)
            } else {
                svg
            }
        }
        Format::Html => {
            html::set_wasm(html::ENGINE_WASM);
            let page = html::page(&model, &placed, &svg, Documents::All);
            if is_context {
                // The glossaries sit beside the picture: appended to the page body.
                let aside = crate::context::glossary_html(ws);
                match page.rfind("</body>").and_then(|i| page.split_at_checked(i)) {
                    Some((head, tail)) => format!("{head}{aside}{tail}"),
                    None => format!("{page}{aside}"),
                }
            } else {
                page
            }
        }
    };
    notes.warnings.extend(page_has_no_marks);
    Ok((out, notes))
}
