//! Fold containers into one box each: `--fold <group id>`.
//!
//! Unlike the page's old in-place fold (which only hid the boxes), this is a model-to-model transform: the layout runs
//! on the folded model, so the boxes below move up and the lines are redrawn. The same transform runs in the browser
//! (wasm) and in the CLI, so a folded render is byte-identical either way.

use std::collections::BTreeSet;

use crate::RenderError;
use crate::model::{Division, Edge, Model, Node, Role};

/// Ids of a group and every container inside it.
fn tree(model: &Model, root: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::from([root.to_owned()]);
    loop {
        let before = set.len();
        for g in &model.groups {
            if g.parent.as_ref().is_some_and(|p| set.contains(p)) {
                set.insert(g.id.clone());
            }
        }
        if set.len() == before {
            return set;
        }
    }
}

/// The id of the box that stands for a folded container.
#[must_use]
pub fn folded_id(group: &str) -> String {
    format!("fold-{group}")
}

/// What the id of a folded container's source box ends with when the container also holds boxes. The page script
/// (`html.rs`) reads the same suffix.
const SOURCES_SUFFIX: &str = ":src";

fn title(icon: Option<&String>, label: &str, count: usize) -> String {
    let head = icon.map_or_else(|| label.to_owned(), |i| format!("{i} {label}"));
    format!("{head} · {count}")
}

/// A copy of the model with each named container folded into one box (and one source box for its sources).
///
/// Lines between boxes inside the container go; lines from or to them end at the folded box, merged when they repeat.
/// A container already inside a folded one is skipped. The model should be validated first.
///
/// # Errors
///
/// Returns [`RenderError::UnknownFold`] for an id that is not a container.
pub fn fold(model: &Model, ids: &[String]) -> Result<Model, RenderError> {
    let mut out = model.clone();
    for id in ids {
        let Some(group) = out.groups.iter().find(|g| &g.id == id).cloned() else {
            // Inside a container folded earlier in this call: nothing left to do.
            if model.groups.iter().any(|g| &g.id == id) {
                continue;
            }
            return Err(RenderError::UnknownFold(id.clone()));
        };
        let gone = tree(&out, id);
        let inside = |g: &Option<String>| g.as_ref().is_some_and(|g| gone.contains(g));
        let fid = folded_id(id);
        let members: Vec<Node> = out
            .nodes
            .iter()
            .filter(|n| inside(&n.group))
            .cloned()
            .collect();
        let sources: Vec<Division> = out
            .divisions
            .iter()
            .filter(|d| inside(&d.group))
            .cloned()
            .collect();
        let ids_in: BTreeSet<String> = members.iter().map(|n| n.id.clone()).collect();
        let src_in: BTreeSet<String> = sources.iter().map(|d| d.id.clone()).collect();
        out.groups.retain(|g| !gone.contains(&g.id));
        // A line cannot start or end on a frame that is no longer drawn.
        for e in &mut out.edges {
            for frame in [&mut e.from_frame, &mut e.to_frame] {
                if inside(frame) {
                    *frame = None;
                }
            }
        }
        // Source lines end at collector boxes, so a collector inside makes the folded box one.
        let collector = members.iter().find(|n| n.role == Role::Collector);
        if let Some(template) = collector.or_else(|| members.first()) {
            let mut node = template.clone();
            node.id.clone_from(&fid);
            node.label = title(group.icon.as_ref(), &group.label, members.len());
            node.icon.clone_from(&group.icon);
            node.detail.clone_from(&group.detail);
            node.when = None;
            node.example.clear();
            node.example_file = None;
            node.parts.clear();
            node.attachments.clear();
            node.tags.clone_from(&group.tags);
            node.group.clone_from(&group.parent);
            node.sources = unique(members.iter().flat_map(|n| n.sources.iter().cloned()));
            // A box has either sources or `unknown`, never both.
            node.unknown = node.sources.is_empty() && members.iter().any(|n| n.unknown);
            out.nodes.retain(|n| !ids_in.contains(&n.id));
            out.nodes.push(node);
            out.edges = merge_edges(&out.edges, &ids_in, &fid);
        }
        if let Some(first) = sources.first() {
            // Beside a folded box the source box needs an id of its own.
            let sid = if members.is_empty() {
                fid
            } else {
                format!("{fid}{SOURCES_SUFFIX}")
            };
            let mut d = first.clone();
            d.id.clone_from(&sid);
            d.label = title(group.icon.as_ref(), &group.label, sources.len());
            d.icon.clone_from(&group.icon);
            d.detail.clone_from(&group.detail);
            d.tags.clone_from(&group.tags);
            d.group.clone_from(&group.parent);
            out.divisions.retain(|x| !src_in.contains(&x.id));
            out.divisions.push(d);
            for n in &mut out.nodes {
                if n.sources.iter().any(|s| src_in.contains(s)) {
                    n.sources = unique(n.sources.iter().map(|s| {
                        if src_in.contains(s) {
                            sid.clone()
                        } else {
                            s.clone()
                        }
                    }));
                }
            }
        }
    }
    Ok(out)
}

fn unique(it: impl Iterator<Item = String>) -> Vec<String> {
    let mut seen = BTreeSet::new();
    it.filter(|s| seen.insert(s.clone())).collect()
}

/// Redirect lines at the folded box, drop the ones inside it, merge duplicates (the first label stays; the merged
/// line is covered only when all of them are).
fn merge_edges(edges: &[Edge], members: &BTreeSet<String>, fid: &str) -> Vec<Edge> {
    let mut out: Vec<Edge> = Vec::new();
    for e in edges {
        let (fi, ti) = (members.contains(&e.from), members.contains(&e.to));
        if fi && ti {
            continue;
        }
        let mut e = e.clone();
        if fi {
            fid.clone_into(&mut e.from);
        }
        if ti {
            fid.clone_into(&mut e.to);
        }
        if let Some(old) = out.iter_mut().find(|o| o.from == e.from && o.to == e.to) {
            old.covered &= e.covered;
            if old.label.is_empty() {
                old.label = e.label;
            }
        } else {
            out.push(e);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const YAML: &str = include_str!("../tests/fixtures/pipeline/model.diagram.yaml");

    #[test]
    fn folding_a_container_keeps_the_model_valid_and_smaller() {
        let model = Model::parse(YAML).expect("fixture parses");
        let folded = fold(&model, &["reports".to_owned(), "people".to_owned()]).expect("folds");
        assert!(folded.nodes.len() < model.nodes.len());
        assert!(folded.nodes.iter().any(|n| n.id == "fold-reports"));
        assert!(folded.divisions.iter().any(|d| d.id == "fold-people"));
        assert_eq!(crate::validate::validate(&folded).len(), 0);
        crate::layout::layout(&folded, "full").expect("lays out");
    }

    #[test]
    fn folding_a_container_with_boxes_and_sources_keeps_them_apart() {
        let model = Model::parse(concat!(
            "title: T\n",
            "groups:\n  - {id: g, label: G}\n",
            "nodes:\n",
            "  - {id: s, kind: source, label: S, color: \"#112233\", group: g}\n",
            "  - {id: d, kind: document, label: D, sources: [s], group: g}\n",
            "  - {id: u, kind: document, label: U, unknown: true, group: g}\n",
            "  - {id: o, kind: program, role: output, label: O}\n",
            "edges:\n  - {from: d, to: o}\n",
        ))
        .expect("parses");
        let folded = fold(&model, &["g".to_owned()]).expect("folds");
        assert_eq!(crate::validate::validate(&folded), vec![]);
        let layout = crate::layout::layout(&folded, "full").expect("lays out");
        let mut ids: Vec<&str> = layout.nodes.iter().map(|n| n.id.as_str()).collect();
        let total = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), total, "two boxes share an id: {ids:?}");
    }

    #[test]
    fn an_unknown_container_is_an_error() {
        let model = Model::parse(YAML).expect("fixture parses");
        assert!(matches!(
            fold(&model, &["nope".to_owned()]),
            Err(RenderError::UnknownFold(_))
        ));
    }

    #[test]
    fn folding_a_container_drops_the_frames_that_named_it() {
        let model = Model::parse(concat!(
            "title: \"T\"\n",
            "groups:\n  - {id: g, label: \"G\"}\n  - {id: h, label: \"H\"}\n",
            "nodes:\n",
            "  - {id: s, kind: source, label: \"S\", color: \"#E69F00\"}\n",
            "  - {id: a, kind: document, role: collector, label: \"A\", sources: [s], group: g}\n",
            "  - {id: b, kind: program, role: output, label: \"B\", group: h}\n",
            "edges:\n  - {from: a, to: b, from_frame: g, to_frame: h}\n",
        ))
        .expect("parses");
        let folded = fold(&model, &["g".to_owned()]).expect("folds");
        assert_eq!(folded.edges[0].from_frame, None);
        assert_eq!(folded.edges[0].to_frame.as_deref(), Some("h"));
        assert_eq!(crate::validate::validate(&folded).len(), 0);
    }

    /// Source lines end at collector boxes: a folded box with a collector inside has to stay one.
    #[test]
    fn a_folded_box_with_a_collector_stays_a_collector() {
        let model = Model::parse(concat!(
            "title: \"T\"\n",
            "groups:\n  - {id: g, label: \"G\"}\n",
            "nodes:\n",
            "  - {id: s, kind: source, label: \"S\", color: \"#E69F00\"}\n",
            "  - {id: b, kind: program, role: output, label: \"B\", group: g}\n",
            "  - {id: a, kind: document, role: collector, label: \"A\", sources: [s], group: g}\n",
            "edges:\n  - {from: a, to: b}\n",
        ))
        .expect("parses");
        let folded = fold(&model, &["g".to_owned()]).expect("folds");
        let node = folded.nodes.iter().find(|n| n.id == "fold-g").expect("box");
        assert_eq!(node.role, crate::model::Role::Collector);
        assert_eq!(node.sources, ["s"]);
        assert_eq!(crate::validate::validate(&folded).len(), 0);
    }
}
