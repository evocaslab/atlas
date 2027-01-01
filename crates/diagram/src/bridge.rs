//! The one safe entry point the browser build calls: model JSON in, SVG or an error out.
//!
//! The page embeds the loaded model as JSON (`Model` is `Serialize`) and calls this through the `evocaslab-atlas-diagram-wasm`
//! crate, so the browser lays the picture out with the same Rust code as the CLI (`render` = validate, `--hide`,
//! `--fold`, layout, SVG), byte for byte.

use serde::Deserialize;
use serde_json::json;

use crate::model::{FULL_VIEW, Model};
use crate::{RenderError, flow, fold, layout, select, svg, validate};

/// What the page asks for.
#[derive(Debug, Deserialize)]
struct Request {
    /// A flowchart instead of a model: drawn by [`flow`] with `fold` naming the lanes or boxes to fold.
    #[serde(default)]
    flow: Option<flow::FlowChart>,
    #[serde(default)]
    model: Option<Model>,
    #[serde(default)]
    view: Option<String>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    hide: Vec<String>,
    #[serde(default)]
    #[serde(deserialize_with = "crate::yaml::or_empty")]
    fold: Vec<String>,
    #[serde(default)]
    density: layout::Density,
    /// Without it the model's own `orientation:` (else columns).
    #[serde(default)]
    orientation: Option<layout::Orientation>,
}

/// The drawn picture and the layout's warnings (manual offsets that could not be applied as written).
fn run(input: &str) -> Result<(String, Vec<String>), RenderError> {
    let req: Request =
        serde_json::from_str(input).map_err(|e| RenderError::Parse(format!("request: {e}")))?;
    if let Some(chart) = &req.flow {
        return Ok((flow::render(&flow::fold(chart, &req.fold)), Vec::new()));
    }
    let Some(base) = &req.model else {
        return Err(RenderError::Parse(
            "request: needs `model` or `flow`".into(),
        ));
    };
    let problems = validate::validate(base);
    if !problems.is_empty() {
        return Err(RenderError::Invalid(problems));
    }
    let model = select::hide(base, &req.hide)?;
    let model = fold::fold(&model, &req.fold)?;
    let placed = layout::layout_in(
        &model,
        req.view.as_deref().unwrap_or(FULL_VIEW),
        req.density,
        req.orientation.unwrap_or_else(|| model.start_orientation()),
    )?;
    Ok((svg::render(&placed), placed.warnings))
}

/// Run one request (a JSON object with `model`, optional `view`, `hide`, `fold`, `density` (`normal`, `compact`),
/// `orientation` (`columns`, `bands`, `layers`, `by-group`)) and answer with JSON:
/// `{"ok":true,"svg":"...","warnings":["..."]}` or `{"ok":false,"error":"..."}`.
#[must_use]
pub fn render_json(input: &str) -> String {
    match run(input) {
        Ok((svg, warnings)) => json!({"ok": true, "svg": svg, "warnings": warnings}).to_string(),
        Err(RenderError::Invalid(ps)) => {
            let lines: Vec<String> = ps.iter().map(ToString::to_string).collect();
            json!({"ok": false, "error": lines.join("\n")}).to_string()
        }
        Err(e) => json!({"ok": false, "error": e.to_string()}).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const YAML: &str = include_str!("../tests/fixtures/pipeline/model.diagram.yaml");

    fn request(extra: &str) -> String {
        let model = Model::parse(YAML).expect("fixture parses");
        let m = serde_json::to_string(&model).expect("serializes");
        format!("{{\"model\":{m}{extra}}}")
    }

    #[test]
    fn the_bridge_draws_the_same_svg_as_the_cli_path() {
        let model = Model::parse(YAML).expect("fixture parses");
        let want = svg::render(&layout::layout(&model, FULL_VIEW).expect("lays out"));
        let got: serde_json::Value =
            serde_json::from_str(&render_json(&request(""))).expect("json");
        assert_eq!(got["svg"].as_str(), Some(want.as_str()));
    }

    #[test]
    fn folding_through_the_bridge_matches_the_cli_fold() {
        let model = Model::parse(YAML).expect("fixture parses");
        let folded = fold::fold(&model, &["reports".to_owned()]).expect("folds");
        let want = svg::render(&layout::layout(&folded, FULL_VIEW).expect("lays out"));
        let got: serde_json::Value =
            serde_json::from_str(&render_json(&request(",\"fold\":[\"reports\"]"))).expect("json");
        assert_eq!(got["svg"].as_str(), Some(want.as_str()));
    }

    #[test]
    fn warnings_come_back_with_the_svg() {
        let ok: serde_json::Value = serde_json::from_str(&render_json(&request(""))).expect("json");
        assert_eq!(ok["warnings"], json!([]));
        // A box pushed straight onto its neighbour: the layout moves it and says so.
        let mut model = Model::parse(YAML).expect("fixture parses");
        let want = layout::layout(&model, FULL_VIEW).expect("lays out");
        let (a, b) = {
            let pair = want
                .nodes
                .iter()
                .filter(|p| p.rect.x == want.nodes[want.nodes.len() - 1].rect.x)
                .collect::<Vec<_>>();
            (pair[0].clone(), pair[1].clone())
        };
        let dy = (b.rect.y - a.rect.y) / 24 * 24;
        let node = model.nodes.iter_mut().find(|n| n.id == a.id).expect("node");
        node.pos = Some(crate::model::Pos { dx: 0, dy });
        let m = serde_json::to_string(&model).expect("serializes");
        let got: serde_json::Value =
            serde_json::from_str(&render_json(&format!("{{\"model\":{m}}}"))).expect("json");
        assert_eq!(got["ok"], true);
        assert_eq!(got["warnings"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn a_bad_request_is_an_error_answer_not_a_panic() {
        let got: serde_json::Value = serde_json::from_str(&render_json("{")).expect("json");
        assert_eq!(got["ok"], false);
    }

    #[test]
    fn a_compact_density_makes_a_lower_picture() {
        let h = |extra: &str| {
            let got: serde_json::Value =
                serde_json::from_str(&render_json(&request(extra))).expect("json");
            let svg = got["svg"].as_str().expect("svg").to_owned();
            svg.split("height=\"")
                .nth(1)
                .and_then(|t| t.split('"').next())
                .and_then(|v| v.parse::<i32>().ok())
                .expect("a height")
        };
        assert!(h(",\"density\":\"compact\"") < h(""));
    }

    #[test]
    fn bands_through_the_bridge_match_the_layout() {
        let model = Model::parse(YAML).expect("fixture parses");
        let placed = layout::layout_in(
            &model,
            FULL_VIEW,
            layout::Density::Normal,
            layout::Orientation::Bands,
        )
        .expect("lays out");
        let want = svg::render(&placed);
        let got: serde_json::Value =
            serde_json::from_str(&render_json(&request(",\"orientation\":\"bands\"")))
                .expect("json");
        assert_eq!(got["svg"].as_str(), Some(want.as_str()));
        assert_eq!(placed.width, 760);
    }

    #[test]
    fn layers_through_the_bridge_match_the_layout() {
        let model = Model::parse(YAML).expect("fixture parses");
        let placed = layout::layout_in(
            &model,
            FULL_VIEW,
            layout::Density::Normal,
            layout::Orientation::Layers,
        )
        .expect("lays out");
        let want = svg::render(&placed);
        let got: serde_json::Value =
            serde_json::from_str(&render_json(&request(",\"orientation\":\"layers\"")))
                .expect("json");
        assert_eq!(got["svg"].as_str(), Some(want.as_str()));
        assert_eq!(placed.orientation, layout::Orientation::Layers);
    }

    #[test]
    fn a_model_that_does_not_validate_is_refused_with_its_problems() {
        let request = r#"{"model":{"title":"T","nodes":[{"id":"a","kind":"program","role":"output","label":"A"}]}}"#;
        let got: serde_json::Value = serde_json::from_str(&render_json(request)).expect("json");
        assert_eq!(got["ok"], false, "{got}");
        let error = got["error"].as_str().expect("text");
        assert!(error.contains("nobody feeds"), "{error}");
    }
}
