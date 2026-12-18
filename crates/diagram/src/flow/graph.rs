//! One level's graph: the arrows between the members of a holder (or the top level), the notes attached to them, and
//! the ports where arrows cross a composite box's frame, grouped into one bus per inner state.
//!
//! The `Graph` it builds is the input of every later phase of the layout.

use std::collections::BTreeMap;

use super::{FlowChart, Graph, PortGroup, PortOffsets, Shape, Tree};

/// Edges at this level (both ends inside the holder, lifted to its direct members), note attachments and ports.
pub(super) fn level_graph(chart: &FlowChart, t: &Tree, holder: Option<usize>) -> Graph {
    let members: Vec<usize> = t.children.get(&holder).cloned().unwrap_or_default();
    let n = members.len();
    let local: BTreeMap<usize, usize> = members.iter().enumerate().map(|(i, &v)| (v, i)).collect();
    let shapes: Vec<Shape> = members.iter().map(|&m| chart.nodes[m].shape).collect();
    let is_note: Vec<bool> = shapes.iter().map(|&s| s == Shape::Note).collect();
    let mut edges: Vec<(usize, usize, usize)> = Vec::new();
    let mut anchor: Vec<Option<usize>> = vec![None; n];
    for (i, e) in chart.edges.iter().enumerate() {
        let (Some(&a), Some(&b)) = (t.index.get(&e.from), t.index.get(&e.to)) else {
            continue;
        };
        let (Some(la), Some(lb)) = (t.lift(a, holder), t.lift(b, holder)) else {
            continue;
        };
        if la == lb {
            continue;
        }
        // A row of a wrapped chart holds only some members: an arrow to another row is drawn by `rows`.
        let (Some(&la), Some(&lb)) = (local.get(&la), local.get(&lb)) else {
            continue;
        };
        match (is_note[la], is_note[lb]) {
            (false, false) => edges.push((la, lb, i)),
            (true, false) if anchor[la].is_none() => anchor[la] = Some(lb),
            (false, true) if anchor[lb].is_none() => anchor[lb] = Some(la),
            _ => {}
        }
    }
    let port_list = holder.map_or_else(Vec::new, |h| level_ports(chart, t, h, &local, &is_note));
    Graph {
        members,
        shapes,
        is_note,
        edges,
        anchor,
        port_list,
    }
}

/// Ports: an arrow between a state inside composite `h` and one outside it runs on to the inner state. Its inner
/// part starts on an extra first row (in) or ends on an extra last row (out), where the outer part meets the frame.
fn level_ports(
    chart: &FlowChart,
    t: &Tree,
    h: usize,
    local: &BTreeMap<usize, usize>,
    is_note: &[bool],
) -> Vec<(usize, usize, bool)> {
    let holder = Some(h);
    let encloses = |v: usize| {
        let mut at = Some(h);
        for _ in 0..=t.parent.len() {
            let Some(p) = at else { break };
            if p == v {
                return true;
            }
            at = t.parent[p];
        }
        false
    };
    let mut port_list: Vec<(usize, usize, bool)> = Vec::new(); // (member, chart edge, enters)
    for (i, e) in chart.edges.iter().enumerate() {
        let (Some(&a), Some(&b)) = (t.index.get(&e.from), t.index.get(&e.to)) else {
            continue;
        };
        let (la, lb) = (t.lift(a, holder), t.lift(b, holder));
        let (inner, outer, enters) = match (la, lb) {
            (None, Some(lb)) => (lb, a, true),
            (Some(la), None) => (la, b, false),
            _ => continue,
        };
        let v = local[&inner];
        if !is_note[v] && chart.nodes[outer].shape != Shape::Note && !encloses(outer) {
            port_list.push((v, i, enters));
        }
    }
    port_list
}

/// Arrows that cross the frame to or from one state share one inner line (a bus), so a state with many arrows from
/// outside does not draw one line each through the frame. A state that is itself a composite shares only between
/// arrows that meet its own frame at one point.
pub(super) fn port_groups(
    chart: &FlowChart,
    port_list: &[(usize, usize, bool)],
    port_off: &PortOffsets,
) -> Vec<PortGroup> {
    let mut port_groups: Vec<PortGroup> = Vec::new();
    let mut group_key: Vec<(usize, bool, Option<i32>, bool)> = Vec::new();
    for &(v, ce, enters) in port_list {
        let key = (
            v,
            enters,
            port_off.get(&(v, ce, enters)).copied(),
            chart.edges[ce].dashed,
        );
        if let Some(g) = group_key.iter().position(|k| *k == key) {
            port_groups[g].2.push(ce);
        } else {
            group_key.push(key);
            port_groups.push((v, enters, vec![ce]));
        }
    }
    port_groups
}
