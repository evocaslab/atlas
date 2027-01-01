//! Drawing a laid-out flowchart as SVG: the shapes, arrow heads, text blocks, the legend and the page around them.
//!
//! The layout (`super::layout`) decides where every box, line and label goes; this module only writes them out, so a
//! change of look (palette, icons, legend words) stays here and a change of geometry stays in the parent.

use std::fmt::Write as _;

use super::seat;
use super::{
    COMPOSITE_PAD, CORNER, Corners, Direction, Drawing, FONT, FlowChart, FlowNode, LINE, Line,
    MARGIN, Role, Shape, TEXT, Theme, Tree, bounds, count, dark_style, escape, kinds, line_paint,
    lines, own_start, paint, plain,
    size::{ICON, TITLE_AIR, TITLE_INSET},
    tier, widest, wrap,
};
use crate::metrics;
use crate::svg::{BORDER, BORDER_STRONG, badge_spot, count_badge};

fn diamond(cx: i32, cy: i32, w: i32, h: i32, attrs: &str) -> String {
    let (hw, hh) = (w / 2, h / 2);
    format!(
        r#"<polygon points="{cx},{} {},{cy} {cx},{} {},{cy}"{attrs} stroke-width="{BORDER_STRONG}"/>"#,
        cy - hh,
        cx + hw,
        cy + hh,
        cx - hw,
    )
}

/// A drawn icon with its top left corner at (x, y), in the colour of the box text.
fn icon(out: &mut String, name: &str, (x, y): (i32, i32), theme: Theme) {
    if let Some(body) = crate::icons::body(name) {
        put!(
            out,
            r#"<g class="ico ico-{name}" transform="translate({x} {y})" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><g{}>{body}</g></g>"#,
            line_paint(Role::Arrow, theme)
        );
    }
}

fn arrow_head(from: (i32, i32), to: (i32, i32), theme: Theme) -> String {
    head_in(from, to, &paint(Role::Head, theme))
}

fn head_in(from: (i32, i32), to: (i32, i32), attrs: &str) -> String {
    let (ux, uy) = ((to.0 - from.0).signum(), (to.1 - from.1).signum());
    // Axis-aligned arrows only: the pieces are horizontal or vertical.
    let (px, py) = (-uy, ux);
    let base = (to.0 - ux * 9, to.1 - uy * 9);
    format!(
        r#"<polygon points="{},{} {},{} {},{}"{attrs}/>"#,
        to.0,
        to.1,
        base.0 + px * 4,
        base.1 + py * 4,
        base.0 - px * 4,
        base.1 - py * 4,
    )
}

fn text_block(
    out: &mut String,
    (x, y): (i32, i32),
    anchor: &str,
    lines: &[String],
    halo: bool,
    theme: Theme,
) {
    let first = y - (count(lines.len()) - 1) * LINE / 2 + 4;
    // The halo is a separate text drawn first, so one line's halo never covers the next line's letters.
    let mut passes = Vec::new();
    if halo {
        let (fill, _) = Role::Halo.colours(theme == Theme::Dark);
        passes.push(format!(
            r#" class="f-halo f-halo-line" fill="{f}" stroke="{f}" stroke-width="4" stroke-linejoin="round""#,
            f = fill.unwrap_or("#FFFFFF")
        ));
    }
    passes.push(paint(Role::Ink, theme));
    for style in passes {
        put!(
            out,
            r#"<text x="{x}" y="{first}" text-anchor="{anchor}" font-size="{TEXT}"{style}>"#
        );
        for (i, line) in lines.iter().enumerate() {
            put!(
                out,
                r#"<tspan x="{x}" dy="{}">{}</tspan>"#,
                if i == 0 { 0 } else { LINE },
                escape(line)
            );
        }
        out.push_str("</text>");
    }
}

/// The icon and the words of one box; a decision's detail lines end `lines` and are drawn smaller and lighter, so
/// the question reads first.
fn box_text(out: &mut String, node: &FlowNode, lines: &[String], (x, y): (i32, i32), theme: Theme) {
    let decision = node.shape == Shape::Decision;
    let mut tx = if node.calls { x - 8 } else { x };
    let mut ty = y;
    if let Some(name) = &node.icon {
        if decision {
            let top = y - (count(lines.len()) * LINE + ICON) / 2;
            icon(out, name, (x - 8, top), theme);
            ty += ICON / 2;
        } else {
            tx += ICON / 2;
            let left = tx - widest(lines) / 2 - ICON;
            icon(out, name, (left, y - 8), theme);
        }
    }
    let small = if decision {
        node.detail.len().min(lines.len())
    } else {
        0
    };
    let (words, detail) = lines.split_at(lines.len() - small);
    if detail.is_empty() {
        text_block(out, (tx, ty), "middle", words, false, theme);
        return;
    }
    let top = ty - (count(lines.len()) - 1) * LINE / 2;
    let middle = top + (count(words.len()) - 1) * LINE / 2;
    text_block(out, (tx, middle), "middle", words, false, theme);
    detail_block(
        out,
        (tx, top + count(words.len()) * LINE + 4),
        detail,
        theme,
    );
}

/// The small lines under a decision's question, one baseline per [`LINE`] from `y`.
fn detail_block(out: &mut String, (x, y): (i32, i32), lines: &[String], theme: Theme) {
    for (i, line) in lines.iter().enumerate() {
        put!(
            out,
            r#"<text x="{x}" y="{}" text-anchor="middle" font-size="10" font-style="italic" opacity="0.8"{}>{}</text>"#,
            y + count(i) * LINE,
            paint(Role::Ink, theme),
            escape(line)
        );
    }
}

/// The UML call-behaviour rake, drawn with lines centred on (x, y).
fn rake(out: &mut String, x: i32, y: i32, theme: Theme) {
    let (top, mid, bot) = (y - 6, y, y + 5);
    put!(
        out,
        r#"<path d="M{x},{top}V{bot}M{},{mid}H{}M{},{mid}V{bot}M{},{mid}V{bot}" fill="none"{} stroke-width="{BORDER_STRONG}"/>"#,
        x - 5,
        x + 5,
        x - 5,
        x + 5,
        paint(Role::Arrow, theme)
    );
}

fn note_shape(x0: i32, y0: i32, x1: i32, y1: i32, theme: Theme) -> String {
    let f = 10.min((x1 - x0) / 3).min((y1 - y0) / 3);
    format!(
        r#"<path d="M{x0},{y0}H{}L{x1},{}V{y1}H{x0}Z"{p} stroke-width="1.2"/><path d="M{},{y0}V{}H{x1}"{l} stroke-width="1.2"/>"#,
        x1 - f,
        y0 + f,
        x1 - f,
        y0 + f,
        p = paint(Role::Note, theme),
        l = line_paint(Role::Note, theme)
    )
}

/// Draw one shape centred on (x, y) with size (w, h).
fn shape_svg(out: &mut String, s: Shape, (x, y, w, h): (i32, i32, i32, i32), theme: Theme) {
    let rect = |rx: i32, role: Role| {
        format!(
            r#"<rect x="{}" y="{}" width="{w}" height="{h}" rx="{rx}"{} stroke-width="{BORDER}"/>"#,
            x - w / 2,
            y - h / 2,
            paint(role, theme)
        )
    };
    match s {
        Shape::Step => out.push_str(&rect(6, Role::Step)),
        Shape::State => out.push_str(&rect((h / 2).min(14), Role::State)),
        Shape::Terminal => out.push_str(&rect(h / 2, Role::Terminal)),
        Shape::Decision | Shape::Merge => {
            out.push_str(&diamond(x, y, w, h, &paint(Role::Decision, theme)));
        }
        Shape::Bar => out.push_str(&rect(2, Role::Solid)),
        Shape::Initial => put!(
            out,
            r#"<circle cx="{x}" cy="{y}" r="{}"{}/>"#,
            w / 2,
            paint(Role::Solid, theme)
        ),
        // Named (wider than high): a double-bordered pill around the name.
        Shape::Final if w != h => {
            out.push_str(&rect(h / 2, Role::Ring));
            put!(
                out,
                r#"<rect x="{}" y="{}" width="{}" height="{}" rx="{}"{} stroke-width="{BORDER}"/>"#,
                x - w / 2 + 3,
                y - h / 2 + 3,
                w - 6,
                h - 6,
                (h - 6) / 2,
                paint(Role::Ring, theme)
            );
        }
        Shape::Final => put!(
            out,
            r#"<circle cx="{x}" cy="{y}" r="{}"{} stroke-width="{BORDER}"/><circle cx="{x}" cy="{y}" r="{}"{}/>"#,
            w / 2 - 1,
            paint(Role::Ring, theme),
            (w / 2 - 6).max(2),
            paint(Role::Solid, theme)
        ),
        Shape::Note => out.push_str(&note_shape(
            x - w / 2,
            y - h / 2,
            x + w / 2,
            y + h / 2,
            theme,
        )),
    }
}

/// Draw one level at the offset (dx, dy): its lanes, arrows, boxes (composite ones with their inside) and labels.
/// `frame` is the composite box (x0, y0, x1, y1) a nested level sits in, where the inner parts of crossing arrows are
/// carried on to its border.
fn draw(
    out: &mut String,
    chart: &FlowChart,
    d: &Drawing,
    (dx, dy): (i32, i32),
    frame: Option<(i32, i32, i32, i32)>,
) {
    draw_bands(out, chart, d, (dx, dy));
    // Arrows first, so the boxes sit on top of any line end.
    draw_routes(out, chart, d, (dx, dy), frame);
    draw_boxes(out, chart, d, (dx, dy));
    draw_labels(out, chart, d, (dx, dy));
}

/// The lanes of one level: each body, then its head with the title.
fn draw_bands(out: &mut String, chart: &FlowChart, d: &Drawing, (dx, dy): (i32, i32)) {
    let theme = chart.theme;
    for band in &d.bands {
        let (x0, y0, x1, y1) = band.body;
        put!(
            out,
            r#"<rect x="{}" y="{}" width="{}" height="{}"{} stroke-width="{BORDER}"/>"#,
            x0 + dx,
            y0 + dy,
            x1 - x0,
            y1 - y0,
            paint(Role::LaneBody, theme)
        );
        let marked = chart.marks && band.id.is_some();
        if marked {
            put!(
                out,
                r#"<g class="m-lane{}" data-lane="{1}"{2} role="button" tabindex="0">"#,
                if chart.interactive { " atlas-lane" } else { "" },
                escape(band.id.as_deref().unwrap_or_default()),
                if chart.interactive {
                    atlas_id(band.id.as_deref().unwrap_or_default())
                } else {
                    String::new()
                }
            );
        }
        let (hx0, hy0, hx1, hy1) = band.head;
        put!(
            out,
            r#"<rect x="{}" y="{}" width="{}" height="{}"{} stroke-width="{BORDER}"/>"#,
            hx0 + dx,
            hy0 + dy,
            hx1 - hx0,
            hy1 - hy0,
            paint(Role::LaneHead, theme)
        );
        let (mut cx, cy) = ((hx0 + hx1) / 2 + dx, (hy0 + hy1) / 2 + dy);
        if let Some(name) = &band.icon {
            cx += ICON / 2;
            icon(
                out,
                name,
                (cx - widest(&band.title) / 2 - ICON, cy - 8),
                theme,
            );
        }
        text_block(out, (cx, cy), "middle", &band.title, false, theme);
        if marked {
            out.push_str("</g>");
        }
    }
}

/// Carry the inner part of an arrow that crosses `frame` on to the frame's border: its first point when it `enters`,
/// else its last one.
fn clip_to_frame(
    pts: &mut [(i32, i32)],
    direction: Direction,
    f: (i32, i32, i32, i32),
    enters: bool,
) {
    let start_side = match direction {
        Direction::Tb => (None, Some(f.1)),
        Direction::Bt => (None, Some(f.3)),
        Direction::Lr => (Some(f.0), None),
        Direction::Rl => (Some(f.2), None),
    };
    let end_side = match direction {
        Direction::Tb => (None, Some(f.3)),
        Direction::Bt => (None, Some(f.1)),
        Direction::Lr => (Some(f.2), None),
        Direction::Rl => (Some(f.0), None),
    };
    let (end, (sx, sy)) = if enters {
        (0, start_side)
    } else {
        (pts.len().saturating_sub(1), end_side)
    };
    if let Some(p) = pts.get_mut(end) {
        *p = (sx.unwrap_or(p.0), sy.unwrap_or(p.1));
    }
}

/// The arrows of one level with their heads, bridges where they cross, and edge marks.
fn draw_routes(
    out: &mut String,
    chart: &FlowChart,
    d: &Drawing,
    (dx, dy): (i32, i32),
    frame: Option<(i32, i32, i32, i32)>,
) {
    let theme = chart.theme;
    let hops = lines::crossings(&d.routes);
    for (ri, (kind, pts)) in d.routes.iter().enumerate() {
        let mut pts: Vec<(i32, i32)> = pts.iter().map(|&(x, y)| (x + dx, y + dy)).collect();
        if let (Some(f), Some(&(_, enters, _))) = (frame, d.ports.iter().find(|p| p.2 == ri)) {
            clip_to_frame(&mut pts, chart.direction, f, enters);
        }
        pts.dedup();
        if pts.len() < 2 {
            continue;
        }
        let last = pts[pts.len() - 1];
        let before = pts[pts.len() - 2];
        let head = *kind != Line::Note && !d.headless.contains(&ri);
        if head {
            // Stop the line at the arrow's base.
            let (ux, uy) = ((last.0 - before.0).signum(), (last.1 - before.1).signum());
            let end = pts.len() - 1;
            pts[end] = (last.0 - ux * 8, last.1 - uy * 8);
        }
        let radius = match chart.corners {
            Corners::Sharp => 0,
            Corners::Rounded => chart.corner_radius.unwrap_or(CORNER),
        };
        let path = lines::path_with_bridges(&pts, &hops, ri, dx, radius);
        let marked = chart
            .marks
            .then(|| d.route_edge.get(ri).copied().flatten())
            .flatten();
        if let Some(e) = marked.map(|ei| &chart.edges[ei]) {
            put!(
                out,
                r#"<g class="m-edge{}" data-from="{}" data-to="{}"{}>"#,
                if chart.interactive { " atlas-edge" } else { "" },
                escape(&e.from),
                escape(&e.to),
                if chart.interactive {
                    atlas_id(&e.id)
                } else {
                    String::new()
                }
            );
        }
        let styled = d
            .route_edge
            .get(ri)
            .copied()
            .flatten()
            .and_then(|ei| chart.edges.get(ei))
            .and_then(|e| kinds::index(chart, &e.kind));
        let dash = match (kind, styled) {
            (Line::Arrow, None) => String::new(),
            (Line::Arrow, Some(k)) => kinds::dash(k),
            (Line::Dashed, _) => r#" stroke-dasharray="6 4""#.to_owned(),
            (Line::Note, _) => r#" stroke-dasharray="2 3""#.to_owned(),
        };
        put!(
            out,
            r#"<path d="{path}" fill="none"{} stroke-width="{BORDER_STRONG}" stroke-linejoin="round"{dash}/>"#,
            styled.map_or_else(|| paint(Role::Arrow, theme), |k| kinds::stroke(k, theme)),
        );
        if head {
            out.push_str(&styled.map_or_else(
                || arrow_head(before, last, theme),
                |k| head_in(before, last, &kinds::fill(k, theme)),
            ));
        }
        let is_default = d
            .route_edge
            .get(ri)
            .copied()
            .flatten()
            .and_then(|ei| chart.edges.get(ei))
            .is_some_and(|e| e.default);
        if is_default {
            let ink = styled.map_or_else(|| paint(Role::Arrow, theme), |k| kinds::stroke(k, theme));
            // On a trunk shared with other outcomes the mark would not say which arrow it means.
            let at = own_start(&d.routes[ri].1, &d.routes)
                .map_or_else(|| midway(pts[0], pts[1]), |(x, y)| (x + dx, y + dy));
            out.push_str(&default_slash(at, &ink));
        }
        // An arrow with words carries its count on the label; a piece inside a frame leaves it to the outer piece.
        if let Some(ei) = d.route_edge.get(ri).copied().flatten()
            && head
            && !d.label_edge.contains(&ei)
            && !d.ports.iter().any(|p| p.2 == ri)
            && let Some(e) = chart.edges.get(ei)
            && e.merged > 1
        {
            let (x, y) = badge_spot(&pts);
            out.push_str(&count_badge(x, y, e.merged));
        }
        if marked.is_some() {
            out.push_str("</g>");
        }
    }
}

/// A point a little way along the first piece of a line.
fn midway(from: (i32, i32), next: (i32, i32)) -> (i32, i32) {
    let (dx, dy) = (next.0 - from.0, next.1 - from.1);
    let step = (dx.abs() + dy.abs()).min(18) / 2;
    (from.0 + dx.signum() * step, from.1 + dy.signum() * step)
}

/// The short stroke across a decision's `else` arrow (the BPMN default-flow mark).
fn default_slash((x, y): (i32, i32), ink: &str) -> String {
    format!(
        r#"<path data-mark="default" d="M{} {}L{} {}" fill="none"{ink} stroke-width="{BORDER_STRONG}"/>"#,
        x - 5,
        y + 5,
        x + 5,
        y - 5
    )
}

/// The boxes of one level, each in a group with its tooltip; a composite box draws its inner level inside it.
fn draw_boxes(out: &mut String, chart: &FlowChart, d: &Drawing, (dx, dy): (i32, i32)) {
    let theme = chart.theme;
    for b in &d.boxes {
        let (x, y) = (b.x + dx, b.y + dy);
        let node = &chart.nodes[b.node];
        let mut tip = plain(&node.text);
        if let Some(extra) = &node.tip {
            tip = format!("{tip} ({})", plain(extra));
        }
        if chart.marks {
            put!(
                out,
                r#"<g class="m-node{}" data-n="{}"{} role="button" tabindex="0"><title>{}</title>"#,
                if chart.interactive {
                    format!(
                        " atlas-node atlas-{}",
                        format!("{:?}", node.shape).to_lowercase()
                    )
                } else {
                    String::new()
                },
                escape(&node.id),
                if chart.interactive {
                    atlas_id(&node.id)
                } else {
                    String::new()
                },
                escape(&tip)
            );
        } else {
            put!(out, "<g><title>{}</title>", escape(&tip));
        }
        if let Some(inner) = d.nested.get(&b.node) {
            let (top, left) = (y - b.h / 2, x - b.w / 2);
            let role = if node.shape == Shape::State {
                Role::Composite
            } else {
                Role::LaneBody
            };
            put!(
                out,
                r#"<rect x="{left}" y="{top}" width="{}" height="{}" rx="14"{} stroke-width="{BORDER}"/>"#,
                b.w,
                b.h,
                paint(role, theme)
            );
            let head = count(b.lines.len()) * LINE + 14;
            let (x0, y0, x1, _) = bounds(inner);
            let ox = left + (b.w - (x1 - x0)) / 2 - x0;
            let (title_x, anchor) = title_seat(chart, inner, (left, b.w, ox), &b.lines);
            text_block(
                out,
                (title_x, top + head / 2 + 1),
                anchor,
                &b.lines,
                false,
                theme,
            );
            put!(
                out,
                r#"<path d="M{left},{}H{}"{} stroke-width="{BORDER}"/>"#,
                top + head,
                left + b.w,
                line_paint(role, theme)
            );
            let oy = top + head + COMPOSITE_PAD - y0;
            out.push_str("</g>");
            draw(
                out,
                chart,
                inner,
                (ox, oy),
                Some((left, top, left + b.w, top + b.h)),
            );
            continue;
        }
        shape_svg(out, node.shape, (x, y, b.w, b.h), theme);
        let rows = node
            .tier
            .as_ref()
            .filter(|_| matches!(node.shape, Shape::Step | Shape::State | Shape::Terminal));
        if let Some(t) = rows {
            let uk = chart.lang.as_deref() == Some("uk");
            let title = y - tier::room(t, uk).1 / 2;
            box_text(out, node, &b.lines, (x, title), theme);
            tier::draw(out, t, uk, (x - b.w / 2, y + b.h / 2, b.w), theme);
        } else if !b.lines.is_empty() {
            box_text(out, node, &b.lines, (x, y), theme);
        }
        if node.calls {
            rake(
                &mut String::new(),
                x + b.w / 2 - 12,
                y + b.h / 2 - 11,
                theme,
            );
        }
        out.push_str("</g>");
    }
}

/// Where a composite's title stands: centred, unless an arrow that crosses the frame's top runs through the text (top
/// to bottom and bottom to top); then it moves to the left or the right end of the heading, whichever is clear.
fn title_seat(
    chart: &FlowChart,
    inner: &Drawing,
    (left, width, ox): (i32, i32, i32),
    lines: &[String],
) -> (i32, &'static str) {
    let centre = (left + width / 2, "middle");
    if matches!(chart.direction, Direction::Lr | Direction::Rl) {
        return centre;
    }
    let crossings: Vec<i32> = inner
        .ports
        .iter()
        .filter_map(|&(_, enters, ri)| {
            let pts = &inner.routes.get(ri)?.1;
            let p = if enters { pts.first() } else { pts.last() };
            p.map(|p| ox + p.0)
        })
        .collect();
    let text = widest(lines);
    let clear = |lo: i32| {
        crossings
            .iter()
            .all(|&c| c < lo - TITLE_AIR || c > lo + text + TITLE_AIR)
    };
    let centred = left + (width - text) / 2;
    if clear(centred) {
        centre
    } else if clear(left + TITLE_INSET) {
        (left + TITLE_INSET, "start")
    } else if clear(left + width - TITLE_INSET - text) {
        (left + width - TITLE_INSET, "end")
    } else {
        centre
    }
}

/// The edge labels of one level, each on a plate in the page colour.
fn draw_labels(out: &mut String, chart: &FlowChart, d: &Drawing, (dx, dy): (i32, i32)) {
    let theme = chart.theme;
    for (i, (.., lines)) in d.labels.iter().enumerate() {
        let (anchor, tx, ty, r) = seat::plate(d, i);
        let heading = d.seats.get(i).copied().flatten();
        // A seated plate is as wide as its rectangle; one beside a line gets a little air.
        let air = if heading.is_some() { 0 } else { 3 };
        let edge = d
            .label_edge
            .get(i)
            .filter(|_| chart.interactive)
            .and_then(|&ei| chart.edges.get(ei));
        if let Some(e) = edge {
            put!(
                out,
                r#"<g class="m-elabel atlas-label" data-from="{}" data-to="{}"{}>"#,
                escape(&e.from),
                escape(&e.to),
                atlas_id(&e.id)
            );
        }
        // A plate in the page colour under the text: a line that runs under a label stops at its edge instead of
        // striking through the letters (the halo alone leaves the line visible between them).
        let (fill, _) = Role::Halo.colours(theme == Theme::Dark);
        let fill = fill.unwrap_or("#FFFFFF");
        // A seated plate hides its own line completely, so the line reads as going in and out.
        let solid = if heading.is_some() { "1" } else { "0.92" };
        let styled = d
            .label_edge
            .get(i)
            .and_then(|&ei| chart.edges.get(ei))
            .and_then(|e| kinds::index(chart, &e.kind));
        put!(
            out,
            r#"<rect class="f-halo f-plate" x="{}" y="{}" width="{}" height="{}" rx="3" fill="{fill}" stroke="{fill}" fill-opacity="{solid}" stroke-opacity="{solid}"/>"#,
            r[0] + dx - air,
            r[1] + dy,
            r[2] - r[0] + 2 * air,
            r[3] - r[1],
        );
        // Every label has the same frame, in its arrow's colour: the words and their line read as one thing.
        let paint = styled.map_or_else(
            || line_paint(Role::Arrow, theme),
            |k| kinds::stroke(k, theme),
        );
        // A kind's paint names no fill, the plain one already says none.
        let framed = if styled.is_some() {
            paint.replacen("class=\"", "fill=\"none\" class=\"k-frame ", 1)
        } else {
            paint.clone()
        };
        put!(
            out,
            r#"<rect data-frame="label" x="{}" y="{}" width="{}" height="{}" rx="3"{framed} stroke-width="1"/>"#,
            r[0] + dx - air,
            r[1] + dy,
            r[2] - r[0] + 2 * air,
            r[3] - r[1],
        );
        if let Some(h) = heading {
            let [a, b, c] = seat::chevron(r, h).map(|(x, y)| (x + dx, y + dy));
            put!(
                out,
                r#"<g class="f-chevron" data-dir="{}"><path d="M{},{} L{},{} L{},{}" fill="none"{paint} stroke-width="1.6"/></g>"#,
                seat::name(h),
                a.0,
                a.1,
                b.0,
                b.1,
                c.0,
                c.1,
            );
        }
        text_block(out, (tx + dx, ty + dy), anchor, lines, true, theme);
        if let Some(e) = d.label_edge.get(i).and_then(|&ei| chart.edges.get(ei))
            && e.merged > 1
        {
            out.push_str(&count_badge(r[2] + dx + air, r[1] + dy, e.merged));
        }
        if edge.is_some() {
            out.push_str("</g>");
        }
    }
}

/// ` data-atlas-id="..."` for a non-empty id.
fn atlas_id(id: &str) -> String {
    if id.is_empty() {
        String::new()
    } else {
        format!(r#" data-atlas-id="{}""#, escape(id))
    }
}

/// One legend entry: what to draw as the sample and the words beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Sample {
    Shape(Shape),
    Composite,
    Calls,
    Dashed,
    Note,
    Guard,
    Lane,
    /// The relation kind of this number in the sorted names.
    Kind(usize),
}

const fn legend_words(s: Sample, uk: bool) -> &'static str {
    match (s, uk) {
        (Sample::Shape(Shape::Initial), false) => "start",
        (Sample::Shape(Shape::Initial), true) => "початок",
        (Sample::Shape(Shape::Final), false) => "end",
        (Sample::Shape(Shape::Final), true) => "кінець",
        (Sample::Shape(Shape::Terminal), false) => "start or end",
        (Sample::Shape(Shape::Terminal), true) => "початок або кінець",
        (Sample::Shape(Shape::Step), false) => "action",
        (Sample::Shape(Shape::Step), true) => "дія",
        (Sample::Shape(Shape::State), false) => "state",
        (Sample::Shape(Shape::State), true) => "стан",
        (Sample::Shape(Shape::Decision), false) => "decision",
        (Sample::Shape(Shape::Decision), true) => "рішення",
        (Sample::Shape(Shape::Merge), false) => "branches meet",
        (Sample::Shape(Shape::Merge), true) => "гілки сходяться",
        (Sample::Shape(Shape::Bar), false) => "parallel split or join",
        (Sample::Shape(Shape::Bar), true) => "паралельний поділ або збір",
        (Sample::Shape(Shape::Note) | Sample::Note, false) => "note",
        (Sample::Shape(Shape::Note) | Sample::Note, true) => "примітка",
        (Sample::Composite, false) => "state with inner states",
        (Sample::Composite, true) => "стан із вкладеними станами",
        (Sample::Calls, false) => "see another diagram",
        (Sample::Calls, true) => "див. іншу діаграму",
        (Sample::Dashed, false) => "asynchronous",
        (Sample::Dashed, true) => "асинхронно",
        (Sample::Guard, false) => "condition",
        (Sample::Guard, true) => "умова",
        (Sample::Lane, false) => "who does it",
        (Sample::Lane, true) => "хто виконує",
        // A kind is named by the model, not by this table.
        (Sample::Kind(_), _) => "",
    }
}

fn legend_samples(chart: &FlowChart, t: &Tree) -> Vec<Sample> {
    let mut used: Vec<Sample> = Vec::new();
    let mut add = |s: Sample| {
        if !used.contains(&s) {
            used.push(s);
        }
    };
    for (v, node) in chart.nodes.iter().enumerate() {
        if t.children.contains_key(&Some(v)) {
            add(Sample::Composite);
        } else if node.shape == Shape::Note {
            add(Sample::Note);
        } else {
            add(Sample::Shape(node.shape));
        }
        if node.calls {
            add(Sample::Calls);
        }
    }
    for e in &chart.edges {
        if e.dashed {
            add(Sample::Dashed);
        }
        if e.label.contains('[') {
            add(Sample::Guard);
        }
    }
    if !chart.lanes.is_empty() {
        add(Sample::Lane);
    }
    for i in 0..kinds::names(chart).len() {
        add(Sample::Kind(i));
    }
    used.sort();
    used
}

/// Draw the sample of one legend entry centred on (x, y) in a 24 x 16 cell.
fn sample_svg(out: &mut String, s: Sample, (x, y): (i32, i32), theme: Theme) {
    match s {
        Sample::Shape(Shape::Initial) => shape_svg(out, Shape::Initial, (x, y, 12, 12), theme),
        Sample::Shape(Shape::Final) => shape_svg(out, Shape::Final, (x, y, 16, 16), theme),
        Sample::Shape(Shape::Merge) => shape_svg(out, Shape::Merge, (x, y, 14, 14), theme),
        Sample::Shape(Shape::Decision) => shape_svg(out, Shape::Decision, (x, y, 22, 16), theme),
        Sample::Shape(Shape::Bar) => shape_svg(out, Shape::Bar, (x, y, 22, 5), theme),
        Sample::Shape(sh) => shape_svg(out, sh, (x, y, 24, 14), theme),
        Sample::Note => out.push_str(&note_shape(x - 10, y - 8, x + 10, y + 8, theme)),
        Sample::Composite => put!(
            out,
            r#"<rect x="{}" y="{}" width="24" height="16" rx="5"{} stroke-width="1.2"/><rect x="{}" y="{}" width="12" height="6" rx="3"{} stroke-width="{BORDER}"/>"#,
            x - 12,
            y - 8,
            paint(Role::Composite, theme),
            x - 6,
            y - 1,
            paint(Role::State, theme)
        ),
        Sample::Calls => rake(out, x, y, theme),
        // The legend draws a kind itself: it needs the chart to know the kind's colour.
        Sample::Kind(_) => {}
        Sample::Dashed => put!(
            out,
            r#"<polyline points="{},{y} {},{y}" fill="none"{} stroke-width="{BORDER_STRONG}" stroke-dasharray="4 3"/>{}"#,
            x - 12,
            x + 4,
            paint(Role::Arrow, theme),
            arrow_head((x, y), (x + 12, y), theme)
        ),
        Sample::Guard => put!(
            out,
            r#"<text x="{x}" y="{}" text-anchor="middle" font-size="{TEXT}"{}>[x]</text>"#,
            y + 4,
            paint(Role::Ink, theme)
        ),
        Sample::Lane => put!(
            out,
            r#"<rect x="{}" y="{}" width="24" height="16"{} stroke-width="{BORDER}"/><rect x="{}" y="{}" width="24" height="5"{} stroke-width="{BORDER}"/>"#,
            x - 12,
            y - 8,
            paint(Role::LaneBody, theme),
            x - 12,
            y - 8,
            paint(Role::LaneHead, theme)
        ),
    }
}

/// The legend sample of a relation kind: its line, pattern and head.
fn kind_sample(out: &mut String, style: kinds::Style, (x, y): (i32, i32), theme: Theme) {
    put!(
        out,
        r#"<polyline points="{},{y} {},{y}" fill="none"{} stroke-width="2"{}/>{}"#,
        x - 12,
        x + 4,
        kinds::stroke(style, theme),
        kinds::dash(style),
        head_in((x, y), (x + 12, y), &kinds::fill(style, theme))
    );
}

/// A short text alternative: what the picture is, then every arrow in order.
fn description(chart: &FlowChart) -> String {
    let name = |id: &str| {
        chart
            .nodes
            .iter()
            .find(|n| n.id == id)
            .map_or_else(|| id.to_owned(), |n| plain(&n.text))
    };
    let way = match chart.direction {
        Direction::Tb => "top to bottom",
        Direction::Bt => "bottom to top",
        Direction::Lr => "left to right",
        Direction::Rl => "right to left",
    };
    let mut text = format!(
        "Diagram, {way}: {} boxes, {} arrows.",
        chart.nodes.len(),
        chart.edges.len()
    );
    for e in &chart.edges {
        put!(text, " {} -> {}", name(&e.from), name(&e.to));
        if !e.label.is_empty() {
            put!(text, " ({})", plain(&e.label).replace('\n', ", "));
        }
        text.push(';');
    }
    text
}

/// The legend for a page of size (w, h): entries in rows below the picture, as wide as the picture (at least 280).
/// Returns the SVG and the page size grown to hold it; empty and unchanged when the chart has no legend.
fn legend_svg(chart: &FlowChart, t: &Tree, (mut w, mut h): (i32, i32)) -> (String, i32, i32) {
    let theme = chart.theme;
    let mut legend = String::new();
    if chart.legend {
        let uk = chart.lang.as_deref() == Some("uk");
        let room = (w - 2 * MARGIN).max(280);
        let names = kinds::names(chart);
        let lane_word = chart.lane_title.as_deref().map(plain);
        let words = |s: Sample| match s {
            Sample::Kind(i) => names.get(i).copied().unwrap_or_default(),
            Sample::Lane if lane_word.is_some() => lane_word.as_deref().unwrap_or_default(),
            _ => legend_words(s, uk),
        };
        let cell = |s: Sample| 24 + 6 + metrics::width(words(s), TEXT, false);
        let mut rows: Vec<Vec<(Sample, i32)>> = vec![Vec::new()];
        let mut at = 0;
        for s in legend_samples(chart, t) {
            if at + cell(s) > room && rows.last().is_some_and(|r| !r.is_empty()) {
                rows.push(Vec::new());
                at = 0;
            }
            if let Some(row) = rows.last_mut() {
                row.push((s, at));
            }
            at += cell(s) + 16;
        }
        let legend_w = rows
            .iter()
            .filter_map(|r| r.last().map(|&(s, x)| x + cell(s)))
            .max()
            .unwrap_or(0)
            + 16;
        let top = h - MARGIN + 12;
        let legend_h = count(rows.len()) * 24 + 8;
        put!(
            legend,
            r#"<g aria-hidden="true"><rect x="{MARGIN}" y="{top}" width="{legend_w}" height="{legend_h}" rx="4"{} stroke-width="{BORDER}"/>"#,
            paint(Role::Legend, theme)
        );
        for (r, row) in rows.iter().enumerate() {
            let cy = top + 16 + count(r) * 24;
            for &(s, x) in row {
                let x0 = MARGIN + 8 + x;
                match s {
                    Sample::Kind(i) => {
                        let style = names.get(i).and_then(|k| kinds::index(chart, k));
                        if let Some(style) = style {
                            kind_sample(&mut legend, style, (x0 + 12, cy), theme);
                        }
                    }
                    // A named end is a pill on the page, so its sample is one too (wider than high).
                    Sample::Shape(Shape::Final)
                        if chart
                            .nodes
                            .iter()
                            .any(|n| n.shape == Shape::Final && !n.text.is_empty()) =>
                    {
                        shape_svg(&mut legend, Shape::Final, (x0 + 12, cy, 24, 14), theme);
                    }
                    _ => sample_svg(&mut legend, s, (x0 + 12, cy), theme),
                }
                put!(
                    legend,
                    r#"<text x="{}" y="{}" font-size="{TEXT}"{}>{}</text>"#,
                    x0 + 30,
                    cy + 4,
                    paint(Role::Muted, theme),
                    escape(words(s))
                );
            }
        }
        legend.push_str("</g>");
        w = w.max(legend_w + 2 * MARGIN);
        h = top + legend_h + MARGIN;
    }
    (legend, w, h)
}

/// The key of the numbered labels below the picture and the legend: one row per number, its words wrapped to the
/// page. Returns the SVG and the page size grown to hold it; empty and unchanged when no label is numbered.
fn key_svg(chart: &FlowChart, d: &Drawing, (w, mut h): (i32, i32)) -> (String, i32, i32) {
    const NUMBER: i32 = 28;
    let entries = d.key_entries();
    let mut key = String::new();
    if entries.is_empty() {
        return (key, w, h);
    }
    let w = w.max(280 + 2 * MARGIN);
    let ink = paint(Role::Ink, chart.theme);
    let mut y = h - MARGIN + 12 + LINE;
    put!(key, r#"<g class="f-key">"#);
    for (number, words) in entries {
        put!(
            key,
            r#"<text x="{MARGIN}" y="{y}" font-size="{TEXT}"{ink}>{number}.</text>"#
        );
        for line in wrap(&words, w - 2 * MARGIN - NUMBER) {
            put!(
                key,
                r#"<text x="{}" y="{y}" font-size="{TEXT}"{ink}>{}</text>"#,
                MARGIN + NUMBER,
                escape(&line)
            );
            y += LINE;
        }
    }
    key.push_str("</g>");
    h = y - LINE + 4 + MARGIN;
    (key, w, h)
}

/// The play button for a page of size (w, h): its own row below the picture (hidden until the script runs). Returns
/// the SVG and the page size grown to hold it; empty and unchanged when the chart is not interactive.
fn play_svg(chart: &FlowChart, (mut w, mut h): (i32, i32)) -> (String, i32, i32) {
    let theme = chart.theme;
    let mut play = String::new();
    if chart.interactive {
        let uk = chart.lang.as_deref() == Some("uk");
        let (play_w, pause_w, step_w) = if uk {
            ("Показати хід", "Пауза", "Крок")
        } else {
            ("Play the flow", "Pause", "Step")
        };
        let bw = [play_w, pause_w, step_w]
            .iter()
            .map(|s| metrics::width(s, TEXT, false))
            .max()
            .unwrap_or(80)
            + 46;
        let top = h - MARGIN + 8;
        // One icon per state (play, pause, step); the script shows the one matching the label.
        let (x, y) = (MARGIN + 14, top + 10);
        let (x6, x7) = (x + 6, x + 7);
        put!(
            play,
            r#"<g class="atlas-play" role="button" tabindex="0" aria-pressed="false" data-play="{play_w}" data-pause="{pause_w}" data-step="{step_w}"><rect x="{MARGIN}" y="{top}" width="{bw}" height="32" rx="16"{} stroke-width="{BORDER_STRONG}"/><g{}><path class="atlas-i-play" d="M{x},{y}l9,6l-9,6z"/><path class="atlas-i-pause" display="none" d="M{x},{y}h3.5v12h-3.5zM{x6},{y}h3.5v12h-3.5z"/><path class="atlas-i-step" display="none" d="M{x},{y}l7,6l-7,6zM{x7},{y}h2.5v12h-2.5z"/></g><text x="{}" y="{}" font-size="{TEXT}"{}>{play_w}</text></g>"#,
            paint(Role::Legend, theme),
            paint(Role::Ink, theme),
            MARGIN + 32,
            top + 21,
            paint(Role::Ink, theme)
        );
        w = w.max(bw + 2 * MARGIN);
        h = top + 32 + MARGIN;
    }
    (play, w, h)
}

/// The whole SVG document: head, title, the drawing, then the legend and the play button below it.
/// Height of the heading that names the lanes.
const LANE_HEADING: i32 = 22;

pub(super) fn write_svg(chart: &FlowChart, t: &Tree, d: &Drawing) -> String {
    let theme = chart.theme;
    let (lo_x, lo_y, hi_x, hi_y) = bounds(d);
    let title_h = chart.title.as_ref().map_or(0, |_| 30);
    let title_w = chart
        .title
        .as_ref()
        .map_or(0, |t| metrics::width(&plain(t), 16, true) + 2 * MARGIN);
    let lane_title = chart.lane_title.as_ref().filter(|_| !d.bands.is_empty());
    let heading_h = lane_title.map_or(0, |_| LANE_HEADING);
    let (dx, dy) = (MARGIN - lo_x, MARGIN - lo_y + title_h + heading_h);
    let w = (hi_x - lo_x + 2 * MARGIN).max(title_w);
    let h = hi_y - lo_y + 2 * MARGIN + title_h + heading_h;
    let (legend, w, h) = legend_svg(chart, t, (w, h));
    let (key, w, h) = key_svg(chart, d, (w, h));
    let (play, w, h) = play_svg(chart, (w, h));

    let alt = chart
        .alt
        .clone()
        .or_else(|| chart.title.clone())
        .unwrap_or_else(|| "Flowchart".to_owned());
    let alt = escape(&plain(&alt));
    let mut out = String::new();
    // A fixed theme keeps its background whatever the page's is, so the script's text has to follow it.
    let (role, class) = match (chart.interactive, theme) {
        (false, _) => ("img", ""),
        (true, Theme::Auto) => ("group", r#" class="atlas-i""#),
        (true, Theme::Light) => ("group", r#" class="atlas-i" data-scheme="light""#),
        (true, Theme::Dark) => ("group", r#" class="atlas-i" data-scheme="dark""#),
    };
    put!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" font-family="{FONT}" role="{role}" aria-label="{alt}"{class}>"#
    );
    put!(
        out,
        "<title>{alt}</title><desc>{}</desc>",
        escape(&description(chart))
    );
    if theme == Theme::Auto {
        out.push_str(&dark_style());
        out.push_str(&kinds::dark_style(chart));
    }
    put!(
        out,
        r#"<rect width="{w}" height="{h}"{}/>"#,
        paint(Role::Bg, theme)
    );
    if let Some(title) = &chart.title {
        put!(
            out,
            r#"<text x="{MARGIN}" y="{}" font-size="16" font-weight="bold"{}>{}</text>"#,
            MARGIN + 14,
            paint(Role::Ink, theme),
            escape(&plain(title))
        );
    }
    if let Some(name) = lane_title {
        put!(
            out,
            r#"<text x="{MARGIN}" y="{}" font-size="{TEXT}" font-weight="bold"{}>{}</text>"#,
            MARGIN + title_h + 14,
            paint(Role::Ink, theme),
            escape(&plain(name))
        );
    }
    draw(&mut out, chart, d, (dx, dy), None);
    out.push_str(&legend);
    out.push_str(&key);
    out.push_str(&play);
    if chart.interactive {
        out.push_str(&crate::interactive::elements());
    }
    out.push_str("</svg>\n");
    out
}
