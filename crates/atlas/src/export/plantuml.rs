//! `atlas export plantuml`: one `@startuml` block per view. A flow or state view is a `PlantUML` state diagram read from
//! the same [`FlowChart`] the SVG renderer draws; every other view is a diagram of nested boxes.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use evocaslab_atlas_diagram::flow::{FlowChart, FlowEdge, FlowNode, Shape};

use super::mermaid::mm_id;
use super::{ExportError, Resolved, flow_chart, is_flow_view, outcome_text, resolve, select, tree};
use crate::load::Workspace;
use crate::model::{Direction, Kind};
use crate::query::Index;

/// Text inside quotes or after a colon: `PlantUML` has no escape for `"`, and a line break is the two characters `\n`.
fn text(t: &str) -> String {
    t.replace('"', "''").replace('\n', "\\n")
}

struct Flow<'a> {
    chart: &'a FlowChart,
    joins: BTreeSet<&'a str>,
    kids: BTreeMap<&'a str, Vec<&'a FlowNode>>,
    /// Decisions with two arrows or more: each is written as its question and a `<<choice>>` the outcomes leave from.
    forks: BTreeSet<&'a str>,
}

impl Flow<'_> {
    fn node(&self, out: &mut String, n: &FlowNode, depth: usize) {
        let pad = "  ".repeat(depth);
        let (id, name) = (mm_id(&n.id), text(&n.text));
        let pseudo = |out: &mut String, kind: &str| {
            writeln!(out, "{pad}state {id} <<{kind}>>").unwrap_or_default();
        };
        match n.shape {
            Shape::Initial => pseudo(out, "start"),
            Shape::Final => pseudo(out, "end"),
            Shape::Merge => pseudo(out, "choice"),
            Shape::Bar if self.joins.contains(n.id.as_str()) => pseudo(out, "join"),
            Shape::Bar => pseudo(out, "fork"),
            Shape::Note => {}
            _ => {
                if let Some(kids) = self.kids.get(n.id.as_str()) {
                    writeln!(out, "{pad}state \"{name}\" as {id} {{").unwrap_or_default();
                    for kid in kids {
                        self.node(out, kid, depth + 1);
                    }
                    writeln!(out, "{pad}}}").unwrap_or_default();
                } else {
                    writeln!(out, "{pad}state \"{name}\" as {id}").unwrap_or_default();
                }
                for line in &n.detail {
                    writeln!(out, "{pad}{id} : {}", text(line)).unwrap_or_default();
                }
                if self.forks.contains(n.id.as_str()) {
                    writeln!(out, "{pad}state {id}_pick <<choice>>").unwrap_or_default();
                }
            }
        }
    }

    fn transitions(&self, out: &mut String) {
        let shapes: BTreeMap<&str, &FlowNode> = self
            .chart
            .nodes
            .iter()
            .map(|n| (n.id.as_str(), n))
            .collect();
        for id in &self.forks {
            writeln!(out, "{0} --> {0}_pick", mm_id(id)).unwrap_or_default();
        }
        let drawn = |e: &&FlowEdge| {
            shapes.contains_key(e.from.as_str()) && shapes.contains_key(e.to.as_str())
        };
        for e in self.chart.edges.iter().filter(drawn) {
            let note = |id: &str| shapes.get(id).filter(|n| n.shape == Shape::Note);
            if let Some((note, other)) = note(&e.from)
                .map(|n| (n, &e.to))
                .or_else(|| note(&e.to).map(|n| (n, &e.from)))
            {
                let (at, words) = (mm_id(other), text(&note.text));
                writeln!(out, "note right of {at} : {words}").unwrap_or_default();
                continue;
            }
            let pick = if self.forks.contains(e.from.as_str()) {
                "_pick"
            } else {
                ""
            };
            let arrow = if e.dashed { "-[dashed]->" } else { "-->" };
            write!(out, "{}{pick} {arrow} {}", mm_id(&e.from), mm_id(&e.to)).unwrap_or_default();
            if !e.label.is_empty() {
                write!(out, " : {}", text(&e.label)).unwrap_or_default();
            }
            out.push('\n');
        }
    }
}

/// A state diagram: a swimlane or a frame is a composite state, and all arrows are written after the states.
fn flow(out: &mut String, chart: &FlowChart, joins: BTreeSet<&str>) {
    let mut kids: BTreeMap<&str, Vec<&FlowNode>> = BTreeMap::new();
    for n in &chart.nodes {
        if let Some(parent) = n.parent.as_deref() {
            kids.entry(parent).or_default().push(n);
        }
    }
    let forks = chart
        .nodes
        .iter()
        .filter(|n| n.shape == Shape::Decision)
        .filter(|n| chart.edges.iter().filter(|e| e.from == n.id).count() > 1)
        .map(|n| n.id.as_str())
        .collect();
    let machine = Flow {
        chart,
        joins,
        kids,
        forks,
    };
    let top: Vec<&FlowNode> = chart.nodes.iter().filter(|n| n.parent.is_none()).collect();
    for n in top.iter().filter(|n| n.lane.is_none()) {
        machine.node(out, n, 0);
    }
    for lane in &chart.lanes {
        let members: Vec<&&FlowNode> = top
            .iter()
            .filter(|n| n.lane.as_deref() == Some(lane.id.as_str()))
            .collect();
        if members.is_empty() {
            continue;
        }
        let id: String = lane
            .id
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        writeln!(out, "state \"{}\" as lane_{id} {{", text(&lane.title)).unwrap_or_default();
        for n in members {
            machine.node(out, n, 1);
        }
        out.push_str("}\n");
    }
    machine.transitions(out);
}

fn box_node(
    out: &mut String,
    r: &Resolved<'_>,
    children: &BTreeMap<&str, Vec<&str>>,
    id: &str,
    depth: usize,
) {
    let Some(e) = r.elements.get(id) else {
        return;
    };
    let kind = match e.kind {
        Kind::Person => "actor",
        Kind::Store => "database",
        Kind::ExternalSystem => "cloud",
        Kind::System | Kind::Container | Kind::Component => "rectangle",
    };
    let pad = "  ".repeat(depth);
    let mut name = text(&e.name);
    if let Some(tech) = &e.tech {
        write!(name, "\\n[{}]", text(tech)).unwrap_or_default();
    }
    match children.get(id) {
        Some(kids) => {
            writeln!(out, "{pad}rectangle \"{name}\" as {} {{", mm_id(id)).unwrap_or_default();
            for kid in kids {
                box_node(out, r, children, kid, depth + 1);
            }
            writeln!(out, "{pad}}}").unwrap_or_default();
        }
        None => writeln!(out, "{pad}{kind} \"{name}\" as {}", mm_id(id)).unwrap_or_default(),
    }
}

fn boxes(out: &mut String, r: &Resolved<'_>) {
    let (roots, children) = tree(r);
    for id in &roots {
        box_node(out, r, &children, id, 0);
    }
    for rel in &r.relations {
        let arrow = if rel.is_async { "..>" } else { "-->" };
        let from = r.elements.get(rel.from.as_str()).copied();
        let label = outcome_text(from, rel).or_else(|| rel.label.clone());
        let words = match (&label, &rel.tech) {
            (Some(l), Some(t)) => Some(format!("{} [{}]", text(l), text(t))),
            (Some(l), None) => Some(text(l)),
            (None, Some(t)) => Some(format!("[{}]", text(t))),
            (None, None) => None,
        };
        write!(out, "{} {arrow} {}", mm_id(&rel.from), mm_id(&rel.to)).unwrap_or_default();
        if let Some(words) = words {
            write!(out, " : {words}").unwrap_or_default();
        }
        out.push('\n');
    }
}

/// One `@startuml <view id>` block per selected view (all views, sorted by id, when `only` is `None`). A `flow` or
/// `state` view becomes a state diagram, where a decision with several outcomes is its question followed by a choice
/// point; every other view becomes nested boxes and arrows.
///
/// # Errors
///
/// [`ExportError`] for an unknown view or a workspace without views.
pub fn plantuml(ws: &Workspace, only: Option<&str>) -> Result<String, ExportError> {
    let index = Index::new(ws);
    let mut charts: Vec<String> = Vec::new();
    for v in select(ws, only)? {
        let r = resolve(ws, &index, v);
        let mut out = format!("@startuml {}\ntitle {}\n", r.view.id, text(&r.view.title));
        let flows = is_flow_view(&r);
        let across = match r.view.direction {
            Some(Direction::Lr) => true,
            None => !flows,
            _ => false,
        };
        if across {
            out.push_str("left to right direction\n");
        }
        if flows {
            let joins = r
                .elements
                .values()
                .filter(|e| e.tags.iter().any(|t| t == "join"))
                .map(|e| e.id.as_str())
                .collect();
            flow(&mut out, &flow_chart(ws, &v.value.id, None, false)?, joins);
        } else {
            boxes(&mut out, &r);
        }
        out.push_str("@enduml\n");
        charts.push(out);
    }
    Ok(charts.join("\n"))
}
