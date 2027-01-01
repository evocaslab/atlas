//! Flow views as a graph: `atlas walk` follows the path with given answers (every branch of a fork), and the lint rules of `atlas validate`
//! find a step that leads nowhere, a decision with an outcome missing, and a cycle with no way out.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use evocaslab_atlas_diagram::flow::{FlowChart, Shape};

use crate::export::flow_chart;
use crate::load::{Code, Doc, Finding, Workspace};
use crate::model::{Pick, View, ViewStyle};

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

/// The guard between the `[ ]` of an arrow's text (`send [approved] / log` gives `approved`), else the whole text.
fn bare(label: &str) -> &str {
    let text = label.trim();
    let Some(inner) = text
        .find('[')
        .and_then(|open| text.get(open.saturating_add(1)..))
    else {
        return text;
    };
    let mut depth = 0_usize;
    for (i, c) in inner.char_indices() {
        match c {
            '[' => depth = depth.saturating_add(1),
            ']' if depth == 0 => return inner.get(..i).unwrap_or(inner).trim(),
            ']' => depth = depth.saturating_sub(1),
            _ => {}
        }
    }
    text
}

/// The guard on an arrow's text; `numbered` drops the `1. ` a `pick: first` decision writes before it.
fn guard_of(label: &str, numbered: bool) -> &str {
    let text = bare(label);
    match text.split_once(". ") {
        Some((n, rest)) if numbered && n.chars().all(|c| c.is_ascii_digit()) => rest,
        _ => text,
    }
}

/// Whether the arrow's guard starts with `lower` (an answer in lower case).
fn answers_to(label: &str, lower: &str, numbered: bool) -> bool {
    guard_of(label, numbered).to_lowercase().starts_with(lower)
}

/// The arrow an answer names: an exact guard, else the one guard that starts with it (`no` for `no: back to worker`),
/// else the one arrow whose whole text starts with it (its label).
fn arrow_for<'a>(
    arrows: &[(&'a str, &'a str, bool)],
    want: &str,
    numbered: bool,
) -> Option<(&'a str, &'a str, bool)> {
    let lower = want.to_lowercase();
    let exact = arrows
        .iter()
        .find(|a| guard_of(a.1, numbered).eq_ignore_ascii_case(want));
    let mut starts = arrows.iter().filter(|a| answers_to(a.1, &lower, numbered));
    let mut labelled = arrows
        .iter()
        .filter(|a| a.1.trim().to_lowercase().starts_with(&lower));
    exact
        .or_else(|| starts.next().filter(|_| starts.next().is_none()))
        .or_else(|| labelled.next().filter(|_| labelled.next().is_none()))
        .copied()
}

fn no_arrow(decision: &str, want: &str, arrows: &[(&str, &str, bool)]) -> String {
    let known: Vec<&str> = arrows.iter().map(|a| bare(a.1)).collect();
    format!(
        "`{decision}` has no arrow `{want}`; its arrows are: {}",
        known.join(", ")
    )
}

/// An arrow of [`outgoing`]: (target, label, is the default).
type Arrow<'a> = (&'a str, &'a str, bool);

/// The arrows a decision takes with the answers `left` for it, `None` when it has none left. A `pick: any` decision
/// takes one arrow per answer (all of its answers at once), every other decision takes the next answer's arrow. An
/// answer that no guard takes goes to the `else` outcome.
fn decide<'a>(
    at: &str,
    decision: &str,
    arrows: &[Arrow<'a>],
    pick: Pick,
    left: &mut Answers,
) -> Result<Option<Vec<Arrow<'a>>>, String> {
    // An answer for the whole id wins over one for its last part.
    let queue = left
        .iter_mut()
        .filter(|(k, _)| matches_key(at, k))
        .max_by_key(|(k, _)| *k == at);
    let wants: Vec<String> = match queue {
        Some((_, q)) if pick == Pick::Any => q.drain(..).collect(),
        Some((_, q)) => q.pop_front().into_iter().collect(),
        None => Vec::new(),
    };
    if wants.is_empty() {
        return Ok(None);
    }
    let numbered = pick == Pick::First;
    let mut taken: Vec<Arrow<'a>> = Vec::new();
    let mut unmatched: Vec<&str> = Vec::new();
    for want in &wants {
        match arrow_for(arrows, want, numbered) {
            Some(a) if !taken.contains(&a) => taken.push(a),
            Some(_) => {}
            None => unmatched.push(want),
        }
    }
    let fallback = arrows.iter().find(|a| a.2).copied();
    if let Some(&want) = unmatched.first() {
        // An answer that fits several guards is not an answer for `else`.
        let lower = want.to_lowercase();
        let ambiguous = arrows.iter().any(|a| {
            answers_to(a.1, &lower, numbered) || a.1.trim().to_lowercase().starts_with(&lower)
        });
        match fallback {
            Some(a) if taken.is_empty() && !ambiguous => taken.push(a),
            _ => return Err(no_arrow(decision, want, arrows)),
        }
    }
    Ok(Some(taken))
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
            let pick = ws
                .elements
                .iter()
                .find(|e| e.value.id == at)
                .and_then(|e| e.value.decision.as_ref())
                .map_or(Pick::One, |d| d.pick);
            if n.shape == Shape::Decision {
                let Some(taken) = decide(&at, &n.text, &arrows, pick, &mut left)? else {
                    lines.push(n.text.clone());
                    ends.push(End::NeedsAnswer(at.clone()));
                    break;
                };
                let names: Vec<&str> = taken.iter().map(|a| bare(a.1)).collect();
                lines.push(format!("{} -> {}", n.text, names.join(" + ")));
                if taken.len() > 1 {
                    forks.push(format!("{}: {}", n.text, names.join(", ")));
                }
                for (to, ..) in taken.iter().skip(1).rev() {
                    todo.push((*to).to_owned());
                }
                let Some(&(to, ..)) = taken.first() else {
                    break;
                };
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
