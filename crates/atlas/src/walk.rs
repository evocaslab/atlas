//! Flow views as a graph: `atlas walk` follows the path with given answers (every branch of a fork), and the lint rules of `atlas validate`
//! find a step that leads nowhere, a decision with an outcome missing, and a cycle with no way out.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use evocaslab_atlas_diagram::flow::{FlowChart, Shape};

use crate::export::flow_chart;
use crate::load::{Code, Doc, Finding, Workspace};
use crate::model::{View, ViewStyle};

/// Most nodes a walk visits before it stops (a loop with answers that never leave it).
const MAX_STEPS: usize = 500;

/// Answers for decisions: a key (an element id, or the last part of one) and the guards to pick, in order.
pub type Answers = BTreeMap<String, VecDeque<String>>;

/// Parse `key=a,b,c` arguments.
///
/// # Errors
///
/// A message when an argument has no `=` or no answers.
pub fn parse_answers(args: &[String]) -> Result<Answers, String> {
    let mut out = Answers::new();
    for arg in args {
        let (key, list) = arg
            .split_once('=')
            .ok_or_else(|| format!("answer `{arg}` is not `decision=a,b,c`"))?;
        let picks: VecDeque<String> = list
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        if key.is_empty() || picks.is_empty() {
            return Err(format!("answer `{arg}` is not `decision=a,b,c`"));
        }
        out.entry(key.to_owned()).or_default().extend(picks);
    }
    Ok(out)
}

/// Why a walk stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum End {
    /// It reached a final (or terminal) node with the given name.
    Final(String),
    /// A decision (id) had no answer left.
    NeedsAnswer(String),
    /// A node (id) with no way on, that is not a final one.
    Stuck(String),
    /// It went on for too long (a loop).
    TooLong,
}

/// The path taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Walk {
    /// One line per node, a decision with the arrow it took (`Gate green? -> no`).
    pub lines: Vec<String>,
    /// Why it stopped: the first branch that did not reach a final node, else the last one that did.
    pub end: End,
    /// One line per fork (a non-decision with several arrows, all of them walked): `Step: A, B`.
    pub forks: Vec<String>,
}

/// Outgoing arrows of a chart: node id to (target, label, is the default), not counting notes.
fn outgoing(chart: &FlowChart) -> BTreeMap<&str, Vec<(&str, &str, bool)>> {
    let notes: BTreeSet<&str> = chart
        .nodes
        .iter()
        .filter(|n| n.shape == Shape::Note)
        .map(|n| n.id.as_str())
        .collect();
    let mut out: BTreeMap<&str, Vec<(&str, &str, bool)>> = BTreeMap::new();
    for e in &chart.edges {
        if !notes.contains(e.from.as_str()) && !notes.contains(e.to.as_str()) {
            out.entry(e.from.as_str()).or_default().push((
                e.to.as_str(),
                e.label.as_str(),
                e.default,
            ));
        }
    }
    out
}

fn matches_key(id: &str, key: &str) -> bool {
    id == key || id.rsplit('.').next() == Some(key)
}

/// Strip the `[ ]` the arrow text puts around a guard.
fn bare(label: &str) -> &str {
    label
        .trim()
        .trim_start_matches('[')
        .trim_end_matches(']')
        .trim()
}

/// Follow one path through a flow view, picking each decision's arrow from `answers`.
///
/// # Errors
///
/// A message for an unknown view, a view without a start node, or an answer that matches no arrow.
pub fn walk(ws: &Workspace, view: &str, answers: &Answers) -> Result<Walk, String> {
    let chart = flow_chart(ws, view, None, false).map_err(|e| e.to_string())?;
    let next = outgoing(&chart);
    let node = |id: &str| chart.nodes.iter().find(|n| n.id == id);
    let start = chart
        .nodes
        .iter()
        .find(|n| n.shape == Shape::Initial)
        .ok_or_else(|| format!("view `{view}` has no node tagged `initial` to start from"))?
        .id
        .clone();
    let mut left = answers.clone();
    let mut lines: Vec<String> = Vec::new();
    let mut ends: Vec<End> = Vec::new();
    let mut forks: Vec<String> = Vec::new();
    // Nodes finished branches visited: a later branch that reaches one of them joins it and stops there.
    let mut earlier: BTreeSet<String> = BTreeSet::new();
    let mut todo: Vec<String> = vec![start];
    let mut steps = 0;
    while let Some(first) = todo.pop() {
        let mut at = first;
        let mut mine: BTreeSet<String> = BTreeSet::new();
        loop {
            steps += 1;
            if steps > MAX_STEPS {
                ends.push(End::TooLong);
                todo.clear();
                break;
            }
            let Some(n) = node(&at) else {
                return Err(format!("`{at}` is not in the view"));
            };
            if earlier.contains(&at) {
                lines.push(format!("{} (joins an earlier branch)", n.text));
                break;
            }
            mine.insert(at.clone());
            let arrows = next.get(at.as_str()).cloned().unwrap_or_default();
            if arrows.is_empty() {
                lines.push(n.text.clone());
                ends.push(if matches!(n.shape, Shape::Final | Shape::Terminal) {
                    End::Final(n.text.clone())
                } else {
                    End::Stuck(at.clone())
                });
                break;
            }
            if n.shape == Shape::Decision {
                let want = left
                    .iter_mut()
                    .find(|(k, _)| matches_key(&at, k))
                    .and_then(|(_, q)| q.pop_front());
                let Some(want) = want else {
                    lines.push(n.text.clone());
                    ends.push(End::NeedsAnswer(at.clone()));
                    break;
                };
                // An exact guard, else the one guard that starts with the answer (`no` for `no: back to worker`).
                let lower = want.to_lowercase();
                let starts: Vec<_> = arrows
                    .iter()
                    .filter(|(_, l, _)| bare(l).to_lowercase().starts_with(&lower))
                    .collect();
                let found = arrows
                    .iter()
                    .find(|(_, l, _)| bare(l).eq_ignore_ascii_case(&want))
                    .or_else(|| (starts.len() == 1).then(|| starts[0]))
                    // No guard takes the answer: the `else` outcome does.
                    .or_else(|| starts.is_empty().then(|| arrows.iter().find(|a| a.2)).flatten());
                let Some(&(to, label, _)) = found else {
                    let known: Vec<&str> = arrows.iter().map(|(_, l, _)| bare(l)).collect();
                    return Err(format!(
                        "`{}` has no arrow `{want}`; its arrows are: {}",
                        n.text,
                        known.join(", ")
                    ));
                };
                lines.push(format!("{} -> {}", n.text, bare(label)));
                to.clone_into(&mut at);
            } else if let [(to, _, _)] = arrows.as_slice() {
                lines.push(n.text.clone());
                (*to).clone_into(&mut at);
            } else {
                // A fork: every arrow is taken. The first one goes on here, the others wait their turn.
                let names: Vec<&str> = arrows
                    .iter()
                    .map(|(to, _, _)| node(to).map_or(*to, |t| t.text.as_str()))
                    .collect();
                lines.push(format!("{} (fork: {})", n.text, names.join(" | ")));
                forks.push(format!("{}: {}", n.text, names.join(", ")));
                for (to, _, _) in arrows.iter().skip(1).rev() {
                    todo.push((*to).to_owned());
                }
                arrows[0].0.clone_into(&mut at);
            }
        }
        earlier.extend(mine);
    }
    let end = ends
        .iter()
        .find(|e| !matches!(e, End::Final(_)))
        .or_else(|| ends.last())
        .cloned()
        .unwrap_or(End::TooLong);
    Ok(Walk { lines, end, forks })
}

/// Lint every `flow` view: dead ends, decisions with a missing outcome, cycles with no exit.
pub fn lint(ws: &Workspace, out: &mut Vec<Finding>) {
    for v in &ws.views {
        lint_lane_names(ws, v, out);
        lint_kind_tones(ws, v, out);
        if v.value.style != Some(ViewStyle::Flow) {
            continue;
        }
        let Ok(chart) = flow_chart(ws, &v.value.id, None, false) else {
            continue;
        };
        lint_chart(&v.file, &v.value.id, &chart, out);
    }
}

/// A name in `lane-order` or `lane-icons` that no lane of the view has does nothing: most likely a typo or a
/// renamed lane. An icon that is not drawn shows nothing either.
fn lint_lane_names(ws: &Workspace, v: &Doc<View>, out: &mut Vec<Finding>) {
    for (lane, value) in &v.value.lane_icons {
        if evocaslab_atlas_diagram::icons::resolve(value).is_none() {
            out.push(Finding::warning(
                Code::Icon,
                &v.file,
                format!("`lane-icons` gives `{lane}` the icon `{value}`, which is not drawn"),
            ));
        }
    }
    if v.value.lane_order.is_empty() && v.value.lane_icons.is_empty() {
        return;
    }
    let Ok(chart) = flow_chart(ws, &v.value.id, None, false) else {
        return;
    };
    let order = v.value.lane_order.iter().map(|n| ("lane-order", n));
    let icons = v.value.lane_icons.keys().map(|n| ("lane-icons", n));
    for (key, name) in order.chain(icons) {
        if !chart.lanes.iter().any(|l| l.id == *name) {
            out.push(Finding::warning(
                Code::LaneOrder,
                &v.file,
                format!("`{key}` names `{name}`, which no element of the view has as its lane"),
            ));
        }
    }
}

/// A kind in `kind-tones` that no arrow of the view has colours nothing: most likely a typo or a renamed kind.
fn lint_kind_tones(ws: &Workspace, v: &Doc<View>, out: &mut Vec<Finding>) {
    if v.value.kind_tones.is_empty() {
        return;
    }
    let Ok(chart) = flow_chart(ws, &v.value.id, None, false) else {
        return;
    };
    for kind in v.value.kind_tones.keys() {
        if !chart.edges.iter().any(|e| e.kind == *kind) {
            out.push(Finding::warning(
                Code::KindTone,
                &v.file,
                format!("`kind-tones` names `{kind}`, which no arrow of the view has as its kind"),
            ));
        }
    }
}

fn lint_chart(file: &str, view: &str, chart: &FlowChart, out: &mut Vec<Finding>) {
    let next = outgoing(chart);
    let degree = |id: &str| next.get(id).map_or(0, Vec::len);
    let flow_nodes: Vec<_> = chart
        .nodes
        .iter()
        .filter(|n| n.shape != Shape::Note)
        .collect();
    for n in &flow_nodes {
        match n.shape {
            Shape::Final | Shape::Terminal if degree(&n.id) == 0 => {}
            Shape::Decision if degree(&n.id) < 2 => out.push(Finding::error(Code::DecisionOutcomes,
                file,
                format!(
                    "view `{view}`: decision \"{}\" draws {} outcome(s); a decision needs at least two arrows, one per outcome",
                    n.text,
                    degree(&n.id)
                ),
            )),
            _ if degree(&n.id) == 0 && n.shape != Shape::Final && n.shape != Shape::Terminal => {
                out.push(Finding::error(Code::DeadEnd,
                    file,
                    format!(
                        "view `{view}`: \"{}\" has no outgoing arrow and is not a `final` node; add the next step or tag it `final`",
                        n.text
                    ),
                ));
            }
            _ => {}
        }
    }
    for group in cycles(
        &flow_nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(),
        &next,
    ) {
        let names: Vec<&str> = group
            .iter()
            .filter_map(|id| chart.nodes.iter().find(|n| n.id == *id))
            .map(|n| n.text.as_str())
            .collect();
        out.push(Finding::error(Code::ClosedCycle,
            file,
            format!(
                "view `{view}`: cycle with no arrow leaving it: {}; add an exit or a decision that leads out",
                names.join(" -> ")
            ),
        ));
    }
}

/// Strongly connected groups that loop (more than one node, or a self-arrow) and have no arrow to a node outside.
fn cycles<'a>(
    ids: &[&'a str],
    next: &BTreeMap<&'a str, Vec<(&'a str, &'a str, bool)>>,
) -> Vec<Vec<&'a str>> {
    let reach = |from: &'a str| -> BTreeSet<&'a str> {
        let mut seen: BTreeSet<&str> = BTreeSet::new();
        let mut todo = vec![from];
        while let Some(x) = todo.pop() {
            for (to, _, _) in next.get(x).into_iter().flatten() {
                if seen.insert(to) {
                    todo.push(to);
                }
            }
        }
        seen
    };
    let reached: BTreeMap<&str, BTreeSet<&str>> = ids.iter().map(|&i| (i, reach(i))).collect();
    let mut done: BTreeSet<&str> = BTreeSet::new();
    let mut found = Vec::new();
    for &id in ids {
        if done.contains(id) || !reached[id].contains(id) {
            continue;
        }
        let group: Vec<&str> = ids
            .iter()
            .copied()
            .filter(|o| reached[id].contains(o) && reached[o].contains(id))
            .collect();
        done.extend(group.iter().copied());
        let leaves = group.iter().any(|g| {
            next.get(g)
                .into_iter()
                .flatten()
                .any(|(to, _, _)| !group.contains(to))
        });
        if !leaves {
            found.push(group);
        }
    }
    found
}
