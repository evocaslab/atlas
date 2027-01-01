//! Fold a lane or a composite box of a flowchart into one box, so the picture lays out again without the detail.
//!
//! A chart-to-chart transform: the layout runs on the folded chart, the boxes below move up and the arrows are drawn
//! again. The page asks for it through the wasm bridge; the static picture is never folded.

use std::collections::BTreeSet;

use super::{FlowChart, FlowEdge, FlowNode, Shape};

/// The id of the box that stands for a folded lane.
#[must_use]
pub fn folded_id(lane: &str) -> String {
    format!("fold-{lane}")
}

/// Ids of a node and everything held inside it.
fn descendants(chart: &FlowChart, root: &str) -> BTreeSet<String> {
    let mut set = BTreeSet::from([root.to_owned()]);
    loop {
        let before = set.len();
        for n in &chart.nodes {
            if n.parent.as_ref().is_some_and(|p| set.contains(p)) {
                set.insert(n.id.clone());
            }
        }
        if set.len() == before {
            return set;
        }
    }
}

/// The number a folded lane shows: its members that say something, or all of them when none does.
fn counted(chart: &FlowChart, members: &BTreeSet<String>) -> usize {
    let spoken = chart
        .nodes
        .iter()
        .filter(|n| members.contains(&n.id) && !n.shape.wordless() && n.shape != Shape::Note)
        .count();
    if spoken == 0 { members.len() } else { spoken }
}

/// A copy of the chart with each named lane or composite box folded into one box.
///
/// A lane becomes a box `fold-<lane>` that stays in its lane (the heading remains, so the lane can be expanded again);
/// a composite box loses what it holds. Arrows between folded boxes inside go, arrows from or to them end at the
/// folded box and lose their words (several merge into one). An id that is neither a lane nor a composite box is
/// skipped.
#[must_use]
pub fn fold(chart: &FlowChart, ids: &[String]) -> FlowChart {
    let mut out = chart.clone();
    for id in ids {
        let (members, rep) = if let Some(lane) = out.lanes.iter().find(|l| &l.id == id).cloned() {
            let members: BTreeSet<String> = out
                .nodes
                .iter()
                .filter(|n| n.lane.as_ref() == Some(id))
                .map(|n| n.id.clone())
                .collect();
            if members.is_empty() {
                continue;
            }
            let counted = counted(&out, &members);
            let first = out.nodes.iter().find(|n| members.contains(&n.id));
            let rep = FlowNode {
                id: folded_id(id),
                text: format!("{} · {counted}", lane.title),
                shape: Shape::Step,
                lane: Some(id.clone()),
                parent: first
                    .and_then(|n| n.parent.clone())
                    .filter(|p| !members.contains(p)),
                calls: false,
                tip: None,
                icon: None,
                detail: Vec::new(),
                tier: None,
            };
            (members, rep)
        } else if out.nodes.iter().any(|n| n.parent.as_ref() == Some(id)) {
            let mut members = descendants(&out, id);
            members.remove(id);
            let Some(mut rep) = out.nodes.iter().find(|n| &n.id == id).cloned() else {
                continue;
            };
            rep.text = format!("{} · {}", rep.text, members.len());
            (members, rep)
        } else {
            continue;
        };
        let rep_id = rep.id.clone();
        let hold = |n: &str| -> String {
            if members.contains(n) {
                rep_id.clone()
            } else {
                n.to_owned()
            }
        };
        let mut nodes: Vec<FlowNode> = Vec::with_capacity(out.nodes.len());
        let mut placed = false;
        for n in &out.nodes {
            if n.id == rep_id {
                continue;
            }
            if members.contains(&n.id) {
                if !placed {
                    nodes.push(rep.clone());
                    placed = true;
                }
            } else {
                nodes.push(n.clone());
            }
        }
        if !placed {
            nodes.push(rep);
        }
        let mut edges: Vec<FlowEdge> = Vec::new();
        for e in &out.edges {
            let (from, to) = (hold(&e.from), hold(&e.to));
            if from == to && (members.contains(&e.from) || members.contains(&e.to)) {
                continue;
            }
            let moved = from != e.from || to != e.to;
            let mut kept = FlowEdge {
                from,
                to,
                ..e.clone()
            };
            if moved {
                kept.label.clear();
            }
            // Only an arrow the fold moved can repeat another one: parallel arrows elsewhere all stay.
            let same = |k: &FlowEdge| {
                k.from == kept.from
                    && k.to == kept.to
                    && k.dashed == kept.dashed
                    && k.kind == kept.kind
            };
            if !moved || !(edges.iter().any(same) || out.edges.iter().any(same)) {
                edges.push(kept);
            }
        }
        out.nodes = nodes;
        out.edges = edges;
    }
    out
}
