//! A view with `style: timeline`, turned into what the renderer draws.

use evocaslab_atlas_diagram::svg::esc;
use evocaslab_atlas_diagram::timeline::{Step, Timeline};

use crate::load::Workspace;
use crate::model::ViewStyle;

/// The timeline of `view`; `None` when the view is of another style or does not exist.
///
/// # Errors
///
/// A step names an element the workspace lacks.
pub(crate) fn chart(
    ws: &Workspace,
    view: &str,
    lang: Option<&str>,
) -> Result<Option<Timeline>, String> {
    let Some(found) = ws
        .views
        .iter()
        .map(|v| &v.value)
        .find(|v| v.id == view && v.style == Some(ViewStyle::Timeline))
    else {
        return Ok(None);
    };
    let steps = found
        .steps
        .iter()
        .map(|step| {
            let element = ws
                .elements
                .iter()
                .map(|e| &e.value)
                .find(|e| e.id == step.element)
                .ok_or_else(|| format!("view {view}: unknown element `{}`", step.element))?;
            let name = lang
                .and_then(|l| element.labels.get(l))
                .unwrap_or(&element.name);
            Ok(Step {
                actor: step.actor.clone(),
                name: name.clone(),
                took: step.took.map(|d| d.0),
                limit: step.limit.map(|d| d.0),
                note: step.note.clone().unwrap_or_default(),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let title = lang
        .and_then(|l| found.labels.get(l))
        .unwrap_or(&found.title);
    Ok(Some(Timeline {
        title: title.clone(),
        steps,
        ..Timeline::default()
    }))
}

/// The picture in a page of its own that scales to a narrow screen.
pub(crate) fn page(title: &str, svg: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width, initial-scale=1\"><title>{}</title><style>body{{margin:0}}svg{{max-width:100%;height:auto}}</style></head><body>\n{svg}</body></html>\n",
        esc(title)
    )
}
