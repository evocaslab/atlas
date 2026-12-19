//! Seating a label on its own line: the line runs into the plate and out of it, and a chevron on the plate points the
//! way the arrow goes, so the words and their line read as one thing without colour.
//!
//! A label that finds no stretch long and free enough becomes a number on its line, and its words move to the key
//! below the picture. Only a line with no room for the number either keeps its words beside it.

use super::labels::{label_place, own_spans, rects_overlap};
use super::lines::runs_through;
use super::{Drawing, LINE, count, widest};

/// The room the chevron takes inside a plate, along the line (a level line) or above or below the words.
pub(super) const CHEVRON: i32 = 10;
/// The line left to see on each side of a plate.
pub(super) const STUB: i32 = 8;
/// A longer label is numbered: a tall plate no longer reads as part of its line.
const MOST_LINES: usize = 2;
/// A decision's guard does not move farther than this from its diamond to find a seat.
const GUARD_REACH: i32 = 105;
/// The air between the words and the sides of their plate.
const PAD: i32 = 4;

/// The way an arrow runs through a seated label, as a unit step.
pub(super) type Heading = (i32, i32);

/// A label's plate: where its text goes (anchor, x, centre y) and the rectangle it covers.
pub(super) fn plate(d: &Drawing, i: usize) -> (&'static str, i32, i32, [i32; 4]) {
    let (x, y, vertical, lines) = &d.labels[i];
    d.seats.get(i).copied().flatten().map_or_else(
        || label_place(*x, *y, *vertical, lines),
        |heading| seated((*x, *y), heading, lines),
    )
}

/// The plate of a label whose centre `at` lies on a line that runs `heading`.
fn seated(
    (x, y): (i32, i32),
    heading: Heading,
    lines: &[String],
) -> (&'static str, i32, i32, [i32; 4]) {
    let (w, h) = (widest(lines) + 2 * PAD, count(lines.len()) * LINE);
    let level = heading.1 == 0;
    let (w, h) = if level {
        (w + CHEVRON, h)
    } else {
        (w, h + CHEVRON)
    };
    let rect = [x - w / 2, y - h / 2, x - w / 2 + w, y - h / 2 + h];
    // The chevron leads: it takes the end of the plate the arrow goes to, and the words move the other way.
    let shift = |step: i32| -step * CHEVRON / 2;
    ("middle", x + shift(heading.0), y + shift(heading.1), rect)
}

/// The chevron of a seated plate: its three points, the middle one forward.
pub(super) fn chevron(r: [i32; 4], heading: Heading) -> [(i32, i32); 3] {
    let (cx, cy) = (i32::midpoint(r[0], r[2]), i32::midpoint(r[1], r[3]));
    let inset = CHEVRON / 2;
    let (tx, ty) = match heading {
        (1, 0) => (r[2] - 2, cy),
        (-1, 0) => (r[0] + 2, cy),
        (_, 1) => (cx, r[3] - 2),
        _ => (cx, r[1] + 2),
    };
    let (bx, by) = (tx - heading.0 * inset, ty - heading.1 * inset);
    let (sx, sy) = (heading.1.abs() * inset, heading.0.abs() * inset);
    [(bx - sx, by - sy), (tx, ty), (bx + sx, by + sy)]
}

/// The name of a heading, for the drawing's markup.
pub(super) const fn name(heading: Heading) -> &'static str {
    match heading {
        (1, 0) => "right",
        (-1, 0) => "left",
        (_, 1) => "down",
        _ => "up",
    }
}

/// Move every label that can onto its own line. `boxes` are the drawn boxes, `diamond` says which route starts at one.
pub(super) fn seat_labels(d: &mut Drawing, from_decision: &dyn Fn(usize) -> bool) {
    d.seats = vec![None; d.labels.len()];
    for i in 0..d.labels.len() {
        let found = find(d, i, from_decision).or_else(|| find_guard(d, i, from_decision));
        if let Some((at, heading)) = found {
            d.labels[i].0 = at.0;
            d.labels[i].1 = at.1;
            d.labels[i].2 = heading.0 == 0;
            d.seats[i] = Some(heading);
        }
    }
    // Then, with every seat taken, the others get numbers in the order of the labels, so a number is stable.
    for i in 0..d.labels.len() {
        if d.seats[i].is_some() {
            continue;
        }
        let number = (d.key_entries().len() + 1).to_string();
        let words = std::mem::replace(&mut d.labels[i].3, vec![number]);
        if let Some((at, heading)) = find_number(d, i, from_decision) {
            d.labels[i].0 = at.0;
            d.labels[i].1 = at.1;
            d.labels[i].2 = heading.0 == 0;
            d.seats[i] = Some(heading);
            d.key.push((i, words.join(" ")));
        } else {
            d.labels[i].3 = words;
        }
    }
}

/// A seat for a decision's guard on a later piece of its line, as near the diamond as it goes: a branch out of a side
/// corner turns after a stub too short for the words.
fn find_guard(
    d: &Drawing,
    i: usize,
    from_decision: &dyn Fn(usize) -> bool,
) -> Option<((i32, i32), Heading)> {
    let edge = *d.label_edge.get(i)?;
    if !from_decision(edge) || d.labels.get(i)?.3.len() > MOST_LINES {
        return None;
    }
    let ri = d.route_edge.iter().position(|e| *e == Some(edge))?;
    d.routes
        .get(ri)?
        .1
        .windows(2)
        .map(|w| (w[0], w[1]))
        .filter(|&(a, b)| a != b)
        .find_map(|(a, b)| on_piece(d, i, (ri, (a, b)), (a, a.0 == b.0), from_decision))
}

/// A place for a number on any piece of its line: the piece the label was beside first, then the longest ones.
fn find_number(
    d: &Drawing,
    i: usize,
    from_decision: &dyn Fn(usize) -> bool,
) -> Option<((i32, i32), Heading)> {
    if let Some(found) = find(d, i, from_decision) {
        return Some(found);
    }
    let edge = *d.label_edge.get(i)?;
    let ri = d.route_edge.iter().position(|e| *e == Some(edge))?;
    let mut pieces: Vec<_> = d
        .routes
        .get(ri)?
        .1
        .windows(2)
        .map(|w| (w[0], w[1]))
        .filter(|&(a, b)| a != b)
        .collect();
    pieces.sort_by_key(|&(a, b)| std::cmp::Reverse((a.0 - b.0).abs() + (a.1 - b.1).abs()));
    pieces.into_iter().find_map(|(a, b)| {
        let middle = (i32::midpoint(a.0, b.0), i32::midpoint(a.1, b.1));
        on_piece(d, i, (ri, (a, b)), (middle, a.0 == b.0), from_decision)
    })
}

/// The nearest place on its own line where label `i` can sit.
fn find(
    d: &Drawing,
    i: usize,
    from_decision: &dyn Fn(usize) -> bool,
) -> Option<((i32, i32), Heading)> {
    let (x, y, vertical, lines) = d.labels.get(i)?;
    let (x, y, vertical) = (*x, *y, *vertical);
    if lines.len() > MOST_LINES {
        return None;
    }
    let edge = *d.label_edge.get(i)?;
    let ri = d.route_edge.iter().position(|e| *e == Some(edge))?;
    let route = &d.routes.get(ri)?.1;
    let (a, b) = route
        .windows(2)
        .map(|w| (w[0], w[1]))
        .find(|&(a, b)| a != b && runs_through(a, b, (x, y), vertical))?;
    on_piece(d, i, (ri, (a, b)), ((x, y), vertical), from_decision)
}

/// A straight piece of a route: the route's index and the piece's two ends.
type Piece = (usize, ((i32, i32), (i32, i32)));

/// The free place nearest to `(x, y)` on the piece `a`-`b` of route `ri` where label `i`'s plate fits.
fn on_piece(
    d: &Drawing,
    i: usize,
    (ri, (a, b)): Piece,
    ((x, y), vertical): ((i32, i32), bool),
    from_decision: &dyn Fn(usize) -> bool,
) -> Option<((i32, i32), Heading)> {
    let lines = &d.labels.get(i)?.3;
    let edge = *d.label_edge.get(i)?;
    let route = &d.routes.get(ri)?.1;
    let heading = ((b.0 - a.0).signum(), (b.1 - a.1).signum());
    let size = seated((0, 0), heading, lines).3;
    let half = if vertical {
        (size[3] - size[1] + 1) / 2
    } else {
        (size[2] - size[0] + 1) / 2
    };
    let here = if vertical { y } else { x };
    let mut spots: Vec<i32> = own_spans((a, b), route, &d.routes)
        .into_iter()
        .map(|(s, e)| (s + half + STUB - 4, e - half - STUB + 4))
        .filter(|(s, e)| s <= e)
        .flat_map(|(s, e)| (s..=e).step_by(2).chain([here.clamp(s, e)]))
        .collect();
    spots.sort_by_key(|&v| ((v - here).abs(), v));
    let from = if vertical { a.1 } else { a.0 };
    let reach = (here - from).abs().max(GUARD_REACH);
    let guard = from_decision(edge) && route.first() == Some(&a);
    spots.into_iter().find_map(|v| {
        let at = if vertical { (x, v) } else { (v, y) };
        if guard && (v - from).abs() > reach {
            return None;
        }
        let r = seated(at, heading, lines).3;
        free(d, i, ri, (a, b), r).then_some((at, heading))
    })
}

/// Whether the rectangle `r`, as label `i`'s plate on the piece `own` of route `ri`, touches nothing else.
fn free(d: &Drawing, i: usize, ri: usize, own: ((i32, i32), (i32, i32)), r: [i32; 4]) -> bool {
    let grown = [r[0] - 1, r[1] - 1, r[2] + 1, r[3] + 1];
    let on_box = d.boxes.iter().any(|b| {
        let half = (b.w / 2, b.h / 2);
        rects_overlap(
            grown,
            [b.x - half.0, b.y - half.1, b.x + half.0, b.y + half.1],
        )
    });
    let on_label = (0..d.labels.len())
        .filter(|&j| j != i)
        .any(|j| rects_overlap(grown, plate(d, j).3));
    let on_line = d.routes.iter().enumerate().any(|(k, (_, pts))| {
        pts.windows(2)
            .filter(|w| !(k == ri && (w[0], w[1]) == own))
            .any(|w| {
                let flat = [
                    w[0].0.min(w[1].0),
                    w[0].1.min(w[1].1),
                    w[0].0.max(w[1].0) + 1,
                    w[0].1.max(w[1].1) + 1,
                ];
                rects_overlap(grown, flat)
            })
    });
    !(on_box || on_label || on_line)
}

#[cfg(test)]
mod tests {
    use crate::flow::{Direction, FlowChart, FlowEdge, FlowNode, Shape, audit, render};

    fn chart(direction: Direction) -> FlowChart {
        let node = |id: &str| FlowNode {
            id: id.to_owned(),
            text: id.to_owned(),
            shape: Shape::Step,
            ..FlowNode::default()
        };
        FlowChart {
            direction,
            nodes: vec![node("pick"), node("pack")],
            edges: vec![FlowEdge {
                from: "pick".to_owned(),
                to: "pack".to_owned(),
                label: "boxed".to_owned(),
                ..FlowEdge::default()
            }],
            ..FlowChart::default()
        }
    }

    #[test]
    fn the_chevron_on_a_label_points_the_way_the_arrow_goes() {
        for (direction, way) in [
            (Direction::Tb, "down"),
            (Direction::Bt, "up"),
            (Direction::Lr, "right"),
            (Direction::Rl, "left"),
        ] {
            let svg = render(&chart(direction));
            let mark = format!(r#"class="f-chevron" data-dir="{way}""#);
            assert!(svg.contains(&mark), "{direction:?}: {svg}");
            let audit = audit(&chart(direction));
            assert_eq!(audit.label_hits, 0, "{direction:?}: {:?}", audit.notes);
        }
    }

    #[test]
    fn a_label_with_no_free_stretch_is_a_number_on_its_line_with_a_key_below() {
        let words =
            "only after the baker has checked the crust, the crumb and the bottom of every loaf";
        for direction in [Direction::Tb, Direction::Lr] {
            let mut chart = chart(direction);
            chart.edges[0].label = words.to_owned();
            let svg = render(&chart);
            // On the line: a seated plate with its chevron, holding the number alone.
            assert!(svg.contains(r#"class="f-chevron""#), "{direction:?}: {svg}");
            assert!(svg.contains(">1</"), "{direction:?}: {svg}");
            let (picture, key) = svg.split_once(r#"<g class="f-key">"#).unwrap_or_default();
            assert!(!picture.contains(">only after"), "{direction:?}: {svg}");
            assert!(key.contains(">1.</text>"), "{direction:?}: {svg}");
            assert!(key.contains(">only after"), "{direction:?}: {svg}");
            assert_eq!(audit(&chart).label_hits, 0, "{direction:?}");
        }
        // A label that does fit its line stays words, and there is no key.
        assert!(!render(&chart(Direction::Tb)).contains("f-key"));
    }

    #[test]
    fn a_seated_label_leaves_its_line_to_see_on_both_sides() {
        for direction in [Direction::Tb, Direction::Lr] {
            let chart = chart(direction);
            let t = crate::flow::tree(&chart);
            let d = crate::flow::layout(&chart, &t, None);
            let r = super::plate(&d, 0).3;
            let (a, b) = (d.routes[0].1[0], d.routes[0].1[d.routes[0].1.len() - 1]);
            let (from, to, near, far) = if direction == Direction::Tb {
                (a.1, b.1, r[1], r[3])
            } else {
                (a.0, b.0, r[0], r[2])
            };
            assert!(near - from >= super::STUB, "{direction:?}: {r:?} {a:?}");
            assert!(to - far >= super::STUB, "{direction:?}: {r:?} {b:?}");
        }
    }
}
