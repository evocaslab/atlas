//! Box sizes: the size of one box from its text and shape, and of a composite box from the level laid out inside it.
//!
//! A composite box runs the whole layout on its inside first (`super::layout`), so sizes and layout call each other.

use std::collections::BTreeMap;

use super::{
    COMPOSITE_PAD, Drawing, FlowChart, FlowNode, Graph, LINE, PortOffsets, Shape, Tree, bounds,
    count, layout, plain, tier, widest, wrap,
};

/// The room an icon takes, with the gap to the text.
pub(super) const ICON: i32 = 20;

/// The space between a composite's title and an arrow that crosses its top edge.
pub(super) const TITLE_AIR: i32 = 8;
/// How far a title moved aside stands from the frame's side.
pub(super) const TITLE_INSET: i32 = 12;

/// A box with its wrapped text and size, in the real (drawn) orientation.
#[derive(Debug, Clone)]
pub(super) struct Boxed {
    pub(super) lines: Vec<String>,
    pub(super) w: i32,
    pub(super) h: i32,
}

fn size_of(node: &FlowNode, uk: bool, sideways: bool, degree: usize) -> Boxed {
    let text = plain(&node.text);
    let rake = if node.calls { 16 } else { 0 };
    // Beside the text of a box, above the text of a diamond.
    let icon = if node.icon.is_some() { ICON } else { 0 };
    match node.shape {
        // (A note draws no tier rows.)
        Shape::Step | Shape::Terminal | Shape::State | Shape::Note => {
            let lines = wrap(&text, if node.shape == Shape::Note { 180 } else { 200 });
            let pad = match node.shape {
                Shape::Terminal => 44,
                Shape::State => 32,
                _ => 28,
            };
            let min = if node.shape == Shape::Note { 60 } else { 84 };
            let mut w = (widest(&lines) + pad + rake + icon).max(min);
            let mut h = (count(lines.len()) * LINE + 18).max(36);
            // A tier box grows by its rows under the title.
            if let Some(t) = node.tier.as_ref().filter(|_| node.shape != Shape::Note) {
                let (rows_w, rows_h) = tier::room(t, uk);
                w = w.max(rows_w + 28);
                h += rows_h;
            }
            Boxed { lines, w, h }
        }
        Shape::Decision => {
            // The text rectangle has to fit in the diamond: tw / w + th / h <= 1. Try a few wraps, keep the smallest.
            let mut best: Option<Boxed> = None;
            let detail: Vec<String> = node.detail.iter().map(|d| plain(d)).collect();
            let filled = |max| {
                let mut lines = wrap(&text, max);
                lines.extend(detail.iter().cloned());
                lines
            };
            for max in [110, 140, 170, 210, 260] {
                let lines = filled(max);
                let tw = widest(&lines);
                let th = count(lines.len()) * LINE + icon;
                let w = (tw * 5 / 3 + 24).max(110);
                let h = (th * 5 / 2 + 8).max(64);
                let better = best.as_ref().is_none_or(|b| w * h < b.w * b.h);
                if better && w <= h * 3 {
                    best = Some(Boxed { lines, w, h });
                }
            }
            best.unwrap_or_else(|| {
                let lines = filled(140);
                let w = widest(&lines) * 5 / 3 + 24;
                let h = (count(lines.len()) * LINE + icon) * 5 / 2 + 8;
                Boxed { lines, w, h }
            })
        }
        Shape::Merge => Boxed {
            lines: Vec::new(),
            w: 30,
            h: 30,
        },
        Shape::Initial => Boxed {
            lines: Vec::new(),
            w: 22,
            h: 22,
        },
        // A named end holds its outcome name; a nameless one is the small ring and dot.
        Shape::Final if text.is_empty() => Boxed {
            lines: Vec::new(),
            w: 26,
            h: 26,
        },
        Shape::Final => {
            let lines = wrap(&text, 160);
            let w = (widest(&lines) + 36).max(72);
            let h = (count(lines.len()) * LINE + 20).max(38);
            Boxed { lines, w, h }
        }
        Shape::Bar => {
            let long = count(degree.max(2)).saturating_mul(44).max(64);
            let (w, h) = if sideways { (6, long) } else { (long, 6) };
            Boxed {
                lines: Vec::new(),
                w,
                h,
            }
        }
    }
}

/// The boxes of one level: each member's size, the drawing inside each composite and the offsets of its ports.
pub(super) struct Sizes {
    pub(super) boxes: Vec<Boxed>,
    pub(super) nested: BTreeMap<usize, Drawing>,
    pub(super) port_off: PortOffsets,
}

/// Composite boxes: their inside first, then their size from it. Each port of the inside gets its offset from the
/// box's centre across the layers, so the outer arrow meets the frame where the inner one leaves it.
pub(super) fn box_sizes(chart: &FlowChart, t: &Tree, g: &Graph, sideways: bool) -> Sizes {
    let mut nested: BTreeMap<usize, Drawing> = BTreeMap::new();
    let mut port_off: PortOffsets = BTreeMap::new();
    let mut boxes: Vec<Boxed> = Vec::with_capacity(g.members.len());
    for (v, &m) in g.members.iter().enumerate() {
        let degree = g.edges.iter().filter(|e| e.0 == v || e.1 == v).count();
        let uk = chart.lang.as_deref() == Some("uk");
        let mut size = size_of(&chart.nodes[m], uk, sideways, degree);
        // Left to right, a box with three arrows out or more is made tall enough to start them well apart.
        let out = count(g.edges.iter().filter(|e| e.0 == v).count());
        let shape = chart.nodes[m].shape;
        if sideways && out >= 3 && matches!(shape, Shape::Step | Shape::State | Shape::Terminal) {
            size.h = size.h.max(out * 16 + 14);
        }
        if t.children.contains_key(&Some(m)) {
            let inner = layout(chart, t, Some(m));
            let (x0, y0, x1, y1) = bounds(&inner);
            let title = wrap(&plain(&chart.nodes[m].text), 240);
            let head = count(title.len()) * LINE + 14;
            let mut w = (x1 - x0 + 2 * COMPOSITE_PAD).max(widest(&title) + 32);
            if !sideways {
                // Wide enough for the title to stand beside every arrow that crosses the top edge (the inside is
                // centred, so a port is `px - centre` from the middle of the frame).
                let centre = (x0 + x1) / 2;
                let room = widest(&title) + TITLE_INSET + TITLE_AIR + 1;
                let offs: Vec<i32> = inner
                    .ports
                    .iter()
                    .filter_map(|&(_, enters, ri)| {
                        let pts = &inner.routes.get(ri)?.1;
                        let p = if enters { pts.first() } else { pts.last() };
                        p.map(|p| p.0 - centre)
                    })
                    .collect();
                let beside = |sign: i32| offs.iter().map(|o| 2 * (room - sign * o)).max();
                if let (Some(l), Some(r)) = (beside(1), beside(-1)) {
                    w = w.max(l.min(r));
                }
            }
            size = Boxed {
                w,
                h: head + COMPOSITE_PAD + (y1 - y0) + COMPOSITE_PAD,
                lines: title,
            };
            // The same arithmetic as `draw` uses to place the inside in the frame.
            for &(ce, enters, ri) in &inner.ports {
                let pts = &inner.routes[ri].1;
                let Some(&(px, py)) = (if enters { pts.first() } else { pts.last() }) else {
                    continue;
                };
                let off = if sideways {
                    py - size.h / 2 + head + COMPOSITE_PAD - y0
                } else {
                    px - size.w / 2 + (size.w - (x1 - x0)) / 2 - x0
                };
                port_off.insert((v, ce, enters), off);
            }
            nested.insert(m, inner);
        }
        boxes.push(size);
    }
    Sizes {
        boxes,
        nested,
        port_off,
    }
}
