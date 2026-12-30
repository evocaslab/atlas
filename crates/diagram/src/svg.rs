//! Writes the layout as SVG text. No fonts are embedded; the text uses a system sans-serif with Cyrillic.

use crate::flow::Theme;
use crate::layout::MEMBER_H;
use crate::layout::{
    ICON_W, KEY_ENTRY_W, KEY_PITCH, KeyEntry, Layout, MIXED_COLOR as MIXED, Mark, PlacedEdge,
    PlacedGroup, PlacedNode, Rect, Shape, Trunk, fit_size, form_reserve, text_room,
};
use crate::metrics;
use crate::model::{ArrowStyle, BoxShape, Lang, LineStyle, UNKNOWN_COLOR};

const FONT: &str = "DejaVu Sans, Arial, Helvetica, sans-serif";
const INK: &str = "#1B1F24";
const GREY: &str = "#444444";

/// The border scale: the default outline, the emphasised one (a source, a decision) and the selected element. The
/// flowchart painter uses the first two; a test holds the pages' style sheets to the third.
pub const BORDER: &str = "1";
/// See [`BORDER`].
pub const BORDER_STRONG: &str = "1.5";
/// See [`BORDER`].
pub const BORDER_SELECTED: &str = "2";

/// Escape text for XML.
#[must_use]
pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn dash(dotted: bool) -> &'static str {
    if dotted {
        r#" stroke-dasharray="2 5" stroke-linecap="round""#
    } else {
        ""
    }
}

/// The dash attributes for a line style set in the model.
fn style_dash(style: LineStyle) -> &'static str {
    match style {
        LineStyle::Solid => "",
        LineStyle::Dashed => r#" stroke-dasharray="8 5""#,
        LineStyle::Dotted => r#" stroke-dasharray="2 5" stroke-linecap="round""#,
    }
}

fn text(x: i32, y: i32, size: i32, weight: &str, content: &str, extra: &str) -> String {
    let fill = if extra.contains("fill=") {
        String::new()
    } else {
        format!(r#" fill="{INK}""#)
    };
    format!(
        r#"<text x="{x}" y="{y}" font-size="{size}" font-weight="{weight}"{fill}{extra}>{}</text>"#,
        esc(content)
    )
}

/// The texts the renderer writes itself, in the model's language: `uk` is the source text, `en` its twin.
fn t(lang: Lang, uk: &str) -> String {
    if lang == Lang::Uk {
        return uk.to_owned();
    }
    let en = match uk {
        "Джерела" => "Sources",
        "Вхідні дані" => "Inputs",
        "Вхідні дані (далі)" => "Inputs (cont.)",
        "Результати" => "Results",
        "Споживачі" => "Consumers",
        "Рамки" => "Boxes",
        "Коли" => "When",
        "Лінії" => "Lines",
        "Підрозділ або джерело" => "Division or source",
        "Документ" => "Document",
        "Дані, не файл" => "Data, not a file",
        "Програма" => "Program",
        "Операція" => "Operation",
        "Коли приходить (під рамкою):" => "When it arrives (under the box):",
        "Формат частини документа:" => "Document part format:",
        "щодня" => "daily",
        "по факту" => "on an event",
        "час не вказано" => "time not stated",
        "Потік даних від джерела" => "Data flow from a source",
        "Джерело невідоме" => "Source unknown",
        "Колір і значок лінії = джерело," => {
            "Line colour and mark = the source,"
        }
        "його видно в рамці зліва;" => "shown in the box on the left;",
        "темна лінія = кілька джерел." => "a dark line = several sources.",
        "Стрілка показує напрямок потоку." => {
            "The arrow shows the direction of flow."
        }
        "Штрихова лінія" => "Dashed line",
        "Крапкова лінія" => "Dotted line",
        "Не покрито" => "Not covered",
        "Вигляд" => "View",
        "Інформаційна модель, вигляд" => "Information model, view",
        other => other,
    };
    en.to_owned()
}

/// Which way a line head points.
#[derive(Clone, Copy)]
enum Dir {
    Right,
    Left,
    Down,
    Up,
}

/// The end of a line with its tip at `(x, y)`: the model's `arrow:` (default filled triangle).
fn head(style: Option<ArrowStyle>, dir: Dir, x: i32, y: i32, color: &str) -> String {
    let style = style.unwrap_or(ArrowStyle::Filled);
    if style == ArrowStyle::Filled {
        return match dir {
            Dir::Right => arrow(x, y, color),
            Dir::Left => arrow_left(x, y, color),
            Dir::Down => arrow_vertical(x, y, true, color),
            Dir::Up => arrow_vertical(x, y, false, color),
        };
    }
    // `along` runs back from the tip, `across` to the side; both in pixels.
    let (dx, dy) = match dir {
        Dir::Right => (1, 0),
        Dir::Left => (-1, 0),
        Dir::Down => (0, 1),
        Dir::Up => (0, -1),
    };
    let points = |spots: &[(i32, i32)]| {
        spots
            .iter()
            .map(|&(along, across)| {
                format!(
                    "{},{}",
                    x - along * dx - across * dy,
                    y - along * dy + across * dx
                )
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    match style {
        ArrowStyle::None | ArrowStyle::Filled => String::new(),
        ArrowStyle::Open => format!(
            r#"<polyline class="head-open" points="{}" fill="none" stroke="{color}" stroke-width="2" stroke-linejoin="round" stroke-linecap="round"/>"#,
            points(&[(9, -4), (0, 0), (9, 4)])
        ),
        ArrowStyle::Diamond => format!(
            r#"<polygon class="head-diamond" points="{}" fill="{color}"/>"#,
            points(&[(0, 0), (8, -4), (16, 0), (8, 4)])
        ),
    }
}

fn arrow(x: i32, y: i32, color: &str) -> String {
    format!(
        r#"<polygon points="{x},{y} {},{} {},{}" fill="{color}"/>"#,
        x - 9,
        y - 4,
        x - 9,
        y + 4
    )
}

/// An arrow head whose tip is at `x`, pointing left.
fn arrow_left(x: i32, y: i32, color: &str) -> String {
    format!(
        r#"<polygon points="{x},{y} {},{} {},{}" fill="{color}"/>"#,
        x + 9,
        y - 4,
        x + 9,
        y + 4
    )
}

/// An arrow head whose tip is at `y`, pointing down (`down`) or up.
fn arrow_vertical(x: i32, y: i32, down: bool, color: &str) -> String {
    let base = if down { y - 9 } else { y + 9 };
    format!(
        r#"<polygon points="{x},{y} {},{base} {},{base}" fill="{color}"/>"#,
        x - 4,
        x + 4
    )
}

/// The vertical pieces of a polyline, tagged with their owner.
fn vertical_pieces<'a>(pts: &[(i32, i32)], owner: &'a str, v: &mut Vec<Vertical<'a>>) {
    for w in pts.windows(2) {
        if w[0].0 == w[1].0 && w[0].1 != w[1].1 {
            v.push((w[0].0, w[0].1.min(w[1].1), w[0].1.max(w[1].1), owner));
        }
    }
}

/// A vertical piece of a line: `(x, top, bottom, owner)`; lines of one owner share buses and do not hop each other.
type Vertical<'a> = (i32, i32, i32, &'a str);

/// The vertical pieces of every line, for the hops.
fn verticals(l: &Layout) -> Vec<Vertical<'_>> {
    let mut v = Vec::new();
    for e in &l.edges {
        for w in e.points.windows(2) {
            if w[0].0 == w[1].0 && w[0].1 != w[1].1 {
                v.push((
                    w[0].0,
                    w[0].1.min(w[1].1),
                    w[0].1.max(w[1].1),
                    e.from.as_str(),
                ));
            }
        }
    }
    for t in &l.trunks {
        v.push((t.spine.0, t.spine.1, t.spine.2, t.id.as_str()));
        for b in &t.branches {
            if let Some((cy, lx)) = b.via {
                v.push((lx, cy.min(b.y), cy.max(b.y), t.id.as_str()));
            }
            vertical_pieces(&b.points, &t.id, &mut v);
        }
    }
    v
}

/// Path data for an orthogonal line, with a small hop over each vertical line of another owner it crosses.
/// Returns the data and the owners of the hopped lines, in path order (the page drops a hop when its line is not lit).
fn hop_path(pts: &[(i32, i32)], owner: &str, vs: &[Vertical<'_>]) -> (String, Vec<String>) {
    const R: i32 = 5;
    let mut d: Vec<String> = Vec::new();
    let mut owners: Vec<String> = Vec::new();
    for (i, &(x, y)) in pts.iter().enumerate() {
        if i == 0 {
            d.push(format!("M{x},{y}"));
            continue;
        }
        let (px, py) = pts[i - 1];
        if py == y && px != x {
            let dir = if x > px { 1 } else { -1 };
            let (lo, hi) = (px.min(x), px.max(x));
            let mut hits: Vec<(i32, &str)> = vs
                .iter()
                .filter(|v| {
                    v.3 != owner && v.0 > lo + 2 * R && v.0 < hi - 2 * R && v.1 < y && y < v.2
                })
                .map(|v| (v.0, v.3))
                .collect();
            hits.sort_unstable();
            hits.dedup_by_key(|h| h.0);
            if dir < 0 {
                hits.reverse();
            }
            let mut last = px;
            for (hx, ho) in hits {
                if (hx - last).abs() < 3 * R {
                    continue;
                }
                owners.push(ho.to_owned());
                let sweep = u8::from(dir > 0);
                d.push(format!(
                    "H{}a{R},{R} 0 0 {sweep} {},0",
                    hx - dir * R,
                    2 * R * dir
                ));
                last = hx;
            }
        }
        d.push(format!("L{x},{y}"));
    }
    (d.join(" "), owners)
}

/// Number of distinct marker shapes; a model may have at most this many sources.
pub const MARKERS: usize = 12;

fn marker_points_a(mark: usize) -> Vec<(i32, i32)> {
    let r = 6;
    match mark {
        2 => [(0, -r - 1), (r + 1, 0), (0, r + 1), (-r - 1, 0)].to_vec(),
        3 => [(0, -r - 1), (r + 1, r), (-r - 1, r)].to_vec(),
        4 => [(-r - 1, -r), (r + 1, -r), (0, r + 1)].to_vec(),
        5 => [
            (-2, -r - 1),
            (2, -r - 1),
            (2, -2),
            (r + 1, -2),
            (r + 1, 2),
            (2, 2),
            (2, r + 1),
            (-2, r + 1),
            (-2, 2),
            (-r - 1, 2),
            (-r - 1, -2),
            (-2, -2),
        ]
        .to_vec(),
        6 => [
            (-r, -3),
            (-3, -r),
            (0, -3),
            (3, -r),
            (r, -3),
            (3, 0),
            (r, 3),
            (3, r),
            (0, 3),
            (-3, r),
            (-r, 3),
            (-3, 0),
        ]
        .to_vec(),
        _ => Vec::new(),
    }
}

fn marker_points_b(mark: usize) -> Vec<(i32, i32)> {
    let r = 6;
    match mark {
        7 => [(-r - 1, 0), (-3, -r), (3, -r), (r + 1, 0), (3, r), (-3, r)].to_vec(),
        8 => [
            (-r - 1, -r),
            (r + 1, -r),
            (r + 1, r),
            (-r - 1, r),
            (-r - 1, 0),
            (0, 0),
            (0, -2),
            (-r - 1, -2),
        ]
        .to_vec(),
        9 => [
            (-r - 1, -r - 1),
            (0, -2),
            (r + 1, -r - 1),
            (r + 1, r + 1),
            (0, 2),
            (-r - 1, r + 1),
        ]
        .to_vec(),
        10 => [
            (0, -r - 2),
            (2, -2),
            (r + 2, 0),
            (2, 2),
            (0, r + 2),
            (-2, 2),
            (-r - 2, 0),
            (-2, -2),
        ]
        .to_vec(),
        11 => [
            (-r - 1, -3),
            (-3, -3),
            (-3, -r - 1),
            (3, -r - 1),
            (3, -3),
            (r + 1, -3),
            (r + 1, 3),
            (3, 3),
            (3, r + 1),
            (-3, r + 1),
            (-3, 3),
            (-r - 1, 3),
        ]
        .to_vec(),
        _ => Vec::new(),
    }
}

/// A small filled shape centred on `(x, y)`: the cue that tells divisions apart without colour.
#[must_use]
pub fn marker(x: i32, y: i32, mark: usize, color: &str) -> String {
    let r = 6;
    let pts = |v: &[(i32, i32)]| {
        v.iter()
            .map(|(dx, dy)| format!("{},{}", x + dx, y + dy))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let k = mark % MARKERS;
    let body = match k {
        0 => format!(r#"<circle cx="{x}" cy="{y}" r="{r}"/>"#),
        1 => format!(
            r#"<rect x="{}" y="{}" width="10" height="10"/>"#,
            x - 5,
            y - 5
        ),
        2..=6 => format!(r#"<polygon points="{}"/>"#, pts(&marker_points_a(k))),
        _ => format!(r#"<polygon points="{}"/>"#, pts(&marker_points_b(k))),
    };
    format!(r##"<g fill="{color}" stroke="#FFFFFF" stroke-width="1.5">{body}</g>"##)
}

/// A box shape set in the model (`kinds:`). `common` holds fill, stroke and dash; every shape stays inside `r`,
/// and its icon sits at the top right, so the text and the lines are not moved.
fn form_shape(form: BoxShape, r: Rect, common: &str, ink: &str) -> String {
    let Rect { x, y, w, h } = r;
    let (ix, iy) = (x + w - 22, y + 5);
    let rect =
        |rx: i32| format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{rx}" {common}/>"#);
    let icon = r##"fill="#FFFFFF""##;
    match form {
        BoxShape::Rect => rect(0),
        BoxShape::Rounded => rect(10),
        BoxShape::Component => format!(
            r#"{}<g class="form-component"><rect x="{ix}" y="{iy}" width="14" height="10" {icon} stroke="{ink}" stroke-width="1"/><rect x="{}" y="{}" width="6" height="2" {icon} stroke="{ink}" stroke-width="1"/><rect x="{}" y="{}" width="6" height="2" {icon} stroke="{ink}" stroke-width="1"/></g>"#,
            rect(2),
            ix - 3,
            iy + 2,
            ix - 3,
            iy + 6
        ),
        BoxShape::Artifact => format!(
            r#"{}<g class="form-artifact"><path d="M{ix},{iy} h8 l4,4 v10 h-12 Z M{},{iy} v4 h4" {icon} stroke="{ink}" stroke-width="1"/></g>"#,
            rect(2),
            ix + 8
        ),
        BoxShape::Database => format!(
            r#"<path class="form-database" d="M{x},{} a{},5 0 0 1 {w},0 V{} a{},5 0 0 1 -{w},0 Z" {common}/><path d="M{x},{} a{},5 0 0 0 {w},0" fill="none" stroke="{ink}" stroke-width="1"/>"#,
            y + 5,
            w / 2,
            y + h - 5,
            w / 2,
            y + 5,
            w / 2
        ),
        BoxShape::Note => format!(
            r#"<path class="form-note" d="M{x},{y} H{} L{},{} V{} H{x} Z" {common}/><path d="M{},{y} V{} H{}" fill="none" stroke="{ink}" stroke-width="1"/>"#,
            x + w - 12,
            x + w,
            y + 12,
            y + h,
            x + w - 12,
            y + 12,
            x + w
        ),
        BoxShape::Actor => {
            let cx = x + w - 14;
            format!(
                r#"{}<g class="form-actor" fill="none" stroke="{ink}" stroke-width="1.2"><circle cx="{cx}" cy="{}" r="2.5"/><path d="M{cx},{} V{} M{},{} H{} M{cx},{} L{},{} M{cx},{} L{},{}"/></g>"#,
                rect(3),
                y + 7,
                y + 10,
                y + 16,
                cx - 4,
                y + 12,
                cx + 4,
                y + 16,
                cx - 3,
                y + 21,
                y + 16,
                cx + 3,
                y + 21
            )
        }
    }
}

/// `color` mixed with white: `pct` percent colour, the rest white. Returns `#RRGGBB`; a non-colour is returned as is.
fn tint(color: &str, pct: u32) -> String {
    let channel = |i: usize| {
        let hex = color.get(1 + 2 * i..3 + 2 * i)?;
        u32::from_str_radix(hex, 16).ok()
    };
    match (channel(0), channel(1), channel(2)) {
        (Some(r), Some(g), Some(b)) if color.len() == 7 => {
            let mix = |c: u32| (c * pct + 255 * (100 - pct)) / 100;
            format!("#{:02X}{:02X}{:02X}", mix(r), mix(g), mix(b))
        }
        _ => color.to_owned(),
    }
}

/// The stroke a box has when its container sets no colour.
const DEFAULT_BOX_COLOR: &str = "#444444";

fn shape(p: &PlacedNode) -> String {
    let Rect { x, y, w, h } = p.rect;
    let owned;
    let (stroke_w, fill) = match p.shape {
        Shape::Source => (BORDER_STRONG, "#FFFFFF"),
        Shape::Document => (BORDER, "#F2F2F2"),
        Shape::Datum => (BORDER, "#FFF6DD"),
        Shape::Program | Shape::Operation if p.color != DEFAULT_BOX_COLOR && !p.dotted => {
            owned = tint(&p.color, 14);
            (BORDER, owned.as_str())
        }
        Shape::Program => (BORDER, "#E6F0FA"),
        Shape::Operation => (BORDER, "#EEF7EA"),
    };
    let d = dash(p.dotted);
    let common = format!(
        r#"fill="{fill}" stroke="{}" stroke-width="{stroke_w}"{d}"#,
        p.color
    );
    if let Some(form) = p.form {
        return form_shape(form, p.rect, &common, &p.color);
    }
    match p.shape {
        Shape::Source => format!(
            r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="{}" {common}/>"#,
            h / 2
        ),
        Shape::Document => format!(
            r#"<path d="M{x},{y} H{} L{},{} V{} H{x} Z" {common}/>"#,
            x + w - 14,
            x + w,
            y + 14,
            y + h
        ),
        Shape::Datum => {
            format!(r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="3" {common}/>"#)
        }
        Shape::Operation => {
            let c = 14;
            let pts = [
                (x + c, y),
                (x + w - c, y),
                (x + w, y + h / 2),
                (x + w - c, y + h),
                (x + c, y + h),
                (x, y + h / 2),
            ]
            .map(|(px, py)| format!("{px},{py}"))
            .join(" ");
            format!(r#"<polygon points="{pts}" {common}/>"#)
        }
        Shape::Program => format!(
            r#"<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="3" {common}/><rect x="{}" y="{}" width="{}" height="{}" rx="2" fill="none" stroke="{}" stroke-width="1"/>"#,
            x + 4,
            y + 4,
            w - 8,
            h - 8,
            p.color
        ),
    }
}

/// The separator under the title and the member rows (attributes, columns) of a box; `ty` is the y the title ended at.
fn compartment(p: &PlacedNode, ty: i32) -> String {
    let Rect { x, w, .. } = p.rect;
    let sep = ty - 8;
    let max_w = w - 20;
    let mut parts = vec![format!(
        r#"<path class="cmp" d="M{x},{sep} H{}" stroke="{}" stroke-width="1" fill="none"/>"#,
        x + w,
        p.color
    )];
    let mut ry = sep + 13;
    for row in &p.members {
        parts.push(text(
            x + 10,
            ry,
            11,
            "400",
            &fit(row, max_w),
            r##" fill="#24292F" class="mem""##,
        ));
        ry += MEMBER_H;
    }
    parts.join("")
}

/// `text` cut with an ellipsis so it is at most `max_w` px wide at 11 px.
fn fit(text: &str, max_w: i32) -> String {
    if metrics::width(text, 11, false) <= max_w {
        return text.to_owned();
    }
    let mut out = String::new();
    for c in text.chars() {
        out.push(c);
        if metrics::width(&format!("{out}…"), 11, false) > max_w {
            out.pop();
            break;
        }
    }
    out.push('…');
    out
}

fn n_i32(len: usize) -> i32 {
    i32::try_from(len).unwrap_or(0)
}

/// The text a screen reader gets after a box's name: its kind, when it arrives, its containers and format tags.
fn node_desc(p: &PlacedNode, l: &Layout) -> String {
    let lang = l.lang;
    let at = match p.shape {
        Shape::Source => 0,
        Shape::Document => 1,
        Shape::Datum => 2,
        Shape::Program => 3,
        Shape::Operation => 4,
    };
    let mut out = vec![l.kind_legends.get(at).cloned().unwrap_or_default()];
    if let Some(when) = &p.when {
        out.push(format!("{}: {}", t(lang, "Коли"), t(lang, when)));
    }
    if !p.groups.is_empty() {
        out.push(p.groups.join(" / "));
    }
    if !p.tags.is_empty() {
        out.push(p.tags.join(", "));
    }
    out.join("; ")
}

/// The drawn icon for an emoji a model names for a box (a person, an outside system, a program, a database): a
/// 16 x 16 line drawing in the ink colour, so it needs no emoji font. Any other icon stays text.
fn icon_svg(icon: &str) -> Option<(&'static str, &'static str)> {
    let name = crate::icons::resolve(icon)?;
    crate::icons::body(name).map(|b| (name, b))
}

/// The name of the drawn icon (in [`crate::icons::ICONS`]) for an emoji a model names for a box, if there is one.
#[must_use]
pub fn icon_name(icon: &str) -> Option<&'static str> {
    match icon.trim_end_matches('\u{fe0f}') {
        "👤" => Some("person"),
        "🌐" => Some("globe"),
        "⚙" => Some("gear"),
        "🗄" => Some("database"),
        // The default icons per kind (`layout::default_icon`).
        "🏢" => Some("building"),
        "📄" => Some("page"),
        "🗂" | "📁" => Some("folder"),
        "▶" => Some("play"),
        _ => None,
    }
}

fn node(p: &PlacedNode, l: &Layout) -> String {
    let label = p.lines.join(" ");
    let mut parts = vec![format!(
        r#"<g class="node" data-id="{}" data-groups="{}" tabindex="0" role="button" aria-label="{}">"#,
        esc(&p.id),
        esc(&p.groups.join(" ")),
        esc(&label)
    )];
    parts.push(format!("<title>{}</title>", esc(&label)));
    parts.push(format!("<desc>{}</desc>", esc(&node_desc(p, l))));
    if p.id.starts_with("fold-") {
        // A folded container: a dashed pile of boxes, so it does not pass for one document.
        for off in [8, 4] {
            let mut back = p.clone();
            back.rect.x += off;
            back.rect.y += off;
            back.dotted = true;
            parts.push(shape(&back));
        }
        let mut front = p.clone();
        front.dotted = true;
        parts.push(shape(&front));
    } else {
        parts.push(shape(p));
    }
    let centered = matches!(p.shape, Shape::Source);
    let shift = if p.icon.is_some() { ICON_W } else { 0 };
    if let Some(st) = &p.stereotype {
        // Small «kind» text above the title; a white halo keeps it readable over a cylinder's rim.
        let extra = r##" fill="#555555" stroke="#FFFFFF" stroke-width="1" paint-order="stroke""##;
        if centered {
            let extra = format!(r#"{extra} text-anchor="middle""#);
            let cx = p.rect.x + p.rect.w / 2 + shift / 2;
            parts.push(text(cx, p.rect.y + 9, 8, "400", st, &extra));
        } else {
            parts.push(text(
                p.rect.x + 10 + shift,
                p.rect.y + 9,
                8,
                "400",
                st,
                extra,
            ));
        }
    }
    if let Some(icon) = &p.icon {
        parts.push(icon_svg(icon).map_or_else(
            || text(p.rect.x + 8, p.rect.y + 23, 16, "400", icon, ""),
            |(name, body)| {
                format!(
                    r#"<g class="ico ico-{name}" transform="translate({} {})" fill="none" stroke="{INK}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">{body}</g>"#,
                    p.rect.x + 8,
                    p.rect.y + 8
                )
            },
        ));
    }
    let mut ty = p.rect.y + 22;
    // The text keeps clear of the icon at the left and of the shape's glyph at the right; a line that is still too
    // wide at the label size is drawn smaller (the layout has broken a word that does not fit even then).
    let reserve = form_reserve(p.form);
    let room = text_room(p.rect.w, p.icon.is_some(), p.form);
    for line in &p.lines {
        let size = fit_size(line, room, centered);
        if centered {
            parts.push(text(
                p.rect.x + p.rect.w / 2 + (shift - reserve) / 2,
                ty,
                size,
                "600",
                line,
                r#" text-anchor="middle""#,
            ));
        } else {
            parts.push(text(p.rect.x + 10 + shift, ty, size, "400", line, ""));
        }
        ty += 16;
    }
    if !p.members.is_empty() {
        parts.push(compartment(p, ty));
        ty += n_i32(p.members.len()) * MEMBER_H + 1;
    }
    if let Some(when) = &p.when {
        let shown = if when == crate::layout::NO_WHEN {
            t(l.lang, when)
        } else {
            when.clone()
        };
        parts.push(when_chip(p.rect.x + 10, ty, when, &shown));
    }
    parts.push(tags(p));
    if let Some(m) = p.mark {
        parts.push(node_mark(p.rect, m));
    }
    parts.push("</g>".to_owned());
    parts.join("")
}

/// Colour of a diff mark.
const fn mark_color(m: Mark) -> &'static str {
    match m {
        Mark::Added => "#1A7F37",
        Mark::Removed => "#CF222E",
        Mark::Changed => "#BF8700",
    }
}

/// The badge character of a diff mark; it says the same without colour.
const fn mark_char(m: Mark) -> &'static str {
    match m {
        Mark::Added => "+",
        Mark::Removed => "\u{2212}",
        Mark::Changed => "~",
    }
}

/// A round badge with the mark's character, centred on `(cx, cy)`.
fn mark_badge(cx: i32, cy: i32, m: Mark) -> String {
    badge("diff-badge", (cx, cy), mark_color(m), 14, mark_char(m))
}

/// The number of lines one drawn line stands for, in a round badge centred on `(cx, cy)`.
pub(crate) fn count_badge(cx: i32, cy: i32, count: u32) -> String {
    badge("line-count", (cx, cy), INK, 11, &count.to_string())
}

fn badge(class: &str, (cx, cy): (i32, i32), fill: &str, size: i32, words: &str) -> String {
    format!(
        r##"<circle class="{class}" cx="{cx}" cy="{cy}" r="9" fill="{fill}" stroke="#FFFFFF" stroke-width="1.5"/>{}"##,
        text(
            cx,
            cy + (size + 3) / 3,
            size,
            "700",
            words,
            r##" text-anchor="middle" fill="#FFFFFF""##
        )
    )
}

/// The outline, badge and (for a removed box) strikethrough of a diff mark on a box.
fn node_mark(r: Rect, m: Mark) -> String {
    let c = mark_color(m);
    let dashed = if m == Mark::Removed {
        r#" stroke-dasharray="7 4""#
    } else {
        ""
    };
    let mut out = format!(
        r#"<rect class="diff-outline" x="{}" y="{}" width="{}" height="{}" rx="7" fill="none" stroke="{c}" stroke-width="3"{dashed}/>"#,
        r.x - 4,
        r.y - 4,
        r.w + 8,
        r.h + 8
    );
    if m == Mark::Removed {
        out = format!(
            r#"{out}<line class="diff-strike" x1="{}" y1="{y}" x2="{}" y2="{y}" stroke="{c}" stroke-width="2"/>"#,
            r.x + 6,
            r.x + r.w - 6,
            y = r.y + 17
        );
    }
    out.push_str(&mark_badge(r.x - 4, r.y - 4, m));
    out
}

/// The middle of the longest piece of a line, where its badge sits.
pub(crate) fn badge_spot(points: &[(i32, i32)]) -> (i32, i32) {
    points
        .windows(2)
        .max_by_key(|w| (w[0].0 - w[1].0).abs() + (w[0].1 - w[1].1).abs())
        .map_or((0, 0), |w| {
            (i32::midpoint(w[0].0, w[1].0), i32::midpoint(w[0].1, w[1].1))
        })
}

/// The legend of the three marks, top right; only drawn when something is marked.
fn mark_legend(l: &Layout) -> String {
    let items = [
        (Mark::Added, "додано"),
        (Mark::Removed, "видалено"),
        (Mark::Changed, "змінено"),
    ];
    let mut parts = vec![r#"<g class="diff-legend">"#.to_owned()];
    let mut x = l.width - 30 - 3 * 112;
    for (m, caption) in items {
        let r = Rect {
            x: x + 4,
            y: 30,
            w: 22,
            h: 14,
        };
        parts.push(node_mark(r, m));
        parts.push(text(x + 36, 42, 12, "400", caption, ""));
        x += 112;
    }
    parts.push("</g>".to_owned());
    parts.join("")
}

/// Fill, border and ink of a format tag: each format has its own hue besides its letters.
fn tag_style(tag: &str) -> (&'static str, &'static str, &'static str) {
    match tag {
        "W" => ("#DCE8F7", "#2B579A", "#1B3A6B"),
        "X" => ("#DDF1E5", "#217346", "#14502F"),
        "GDoc" => ("#E8F0FE", "#1A73E8", "#174EA6"),
        "GSheet" => ("#E6F4EA", "#0F9D58", "#0B6B3A"),
        "GSlides" => ("#FEF3D0", "#B58105", "#6B4A00"),
        "PDF" => ("#FBE3E0", "#B3261E", "#7A1A14"),
        "PPT" => ("#FDE9D3", "#C2410C", "#7C2D0A"),
        "TXT" => ("#EEEEEE", "#57606A", "#24292F"),
        "TXT+IMG" => ("#EBE3F5", "#6F42C1", "#44286F"),
        "IMG" => ("#FFF0D9", "#B35900", "#6B3600"),
        _ => ("#F3F4F6", "#6B7280", "#24292F"),
    }
}

/// The full name of a format tag, for the hover title and the tooltip.
pub(crate) fn tag_name(tag: &str) -> &'static str {
    match tag {
        "W" => "Word",
        "X" => "Excel",
        "GDoc" => "Google Docs",
        "GSheet" => "Google Sheets",
        "GSlides" => "Google Slides",
        "PDF" => "PDF",
        "PPT" => "PowerPoint",
        "TXT" => "Text",
        "TXT+IMG" => "Text + images",
        "IMG" => "Image",
        _ => "Document",
    }
}

/// Format tags (W, X, PDF …) along the bottom edge of a box with document parts.
fn tags(p: &PlacedNode) -> String {
    let mut x = p.rect.x + 10;
    let y = p.rect.y + p.rect.h - 17;
    let mut out: Vec<String> = Vec::new();
    if !p.tags.is_empty() {
        // A page icon says "document formats" before the letters do.
        out.push(format!(
            r##"<path class="docicon" transform="translate({x} {y})" d="M1 .5h6l3 3v9H1z M7 .5v3h3" fill="#FFFFFF" stroke="#57606A" stroke-width="1.1" stroke-linejoin="round"/>"##
        ));
        x += 15;
    }
    for tag in &p.tags {
        let (fill, border, ink) = tag_style(tag);
        let w = metrics::width(tag, 10, true) + 10;
        out.push(format!(
            r#"<g class="ftag"><title>{}</title><rect x="{x}" y="{y}" width="{w}" height="13" rx="3" fill="{fill}" stroke="{border}"/>{}</g>"#,
            esc(tag_name(tag)),
            text(
                x + 5,
                y + 10,
                10,
                "700",
                tag,
                &format!(r#" fill="{ink}""#),
            )
        ));
        x += w + 4;
    }
    if p.files > 0 {
        let count = p.files.to_string();
        let w = metrics::width(&count, 10, true) + 26;
        let ax = p.rect.x + p.rect.w - w - 8;
        out.push(format!(
            r##"<g class="clip"><rect x="{ax}" y="{y}" width="{w}" height="14" rx="7" fill="#EEF2F7" stroke="#6B7280"/><path transform="translate({tx} {ty})" d="M7 3L3.2 6.8a1.5 1.5 0 0 0 2.1 2.1L9 5.2a2.6 2.6 0 0 0-3.7-3.7L1.7 5.1" fill="none" stroke="#374151" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/>{num}</g>"##,
            tx = ax + 6,
            ty = y + 1,
            num = text(ax + 20, y + 11, 10, "700", &count, r##" fill="#374151""##)
        ));
    }
    out.join("")
}

/// How a "when" cue reads: on a schedule, when it happens, or not stated.
fn when_style(when: &str) -> (&'static str, &'static str, &'static str, bool) {
    if when == crate::layout::NO_WHEN {
        ("question", "#F3F4F6", "#6B7280", true)
    } else if when.contains("факту") {
        ("bolt", "#FFF3D6", "#B35900", false)
    } else {
        ("clock", "#E6F0FA", "#2B579A", false)
    }
}

/// The width of a "when" chip: the drawn icon, the text and the padding. The page can swap the text for English
/// (longer, "on an event"), so the pill fits the wider of the two.
fn when_chip_width(when: &str, shown: &str) -> i32 {
    let en = t(crate::model::Lang::En, when);
    metrics::width(shown, 11, false).max(metrics::width(&en, 11, false)) + 26
}

/// The "when" chip: a small pill, filled by kind (schedule, event, unknown), with a drawn icon (no emoji font).
fn when_chip(x: i32, y: i32, when: &str, shown: &str) -> String {
    let (icon, fill, border, dotted) = when_style(when);
    let w = when_chip_width(when, shown);
    let body = crate::icons::body(icon).unwrap_or_default();
    format!(
        r#"<rect x="{x}" y="{}" width="{w}" height="15" rx="7.5" fill="{fill}" stroke="{border}"{}/><g class="ico ico-{icon}" transform="translate({} {}) scale(0.69)" fill="none" stroke="{border}" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round">{body}</g>{}"#,
        y - 11,
        dash(dotted),
        x + 5,
        y - 9,
        text(x + 19, y, 11, "400", shown, &format!(r#" fill="{border}""#))
    )
}

/// A container frame: a tinted header band with the icon, the label and the number of boxes inside.
fn group(g: &PlacedGroup, nodes: &[PlacedNode]) -> String {
    let r = g.rect;
    // A drawn icon (the default folder too) is a small drawing before the text, so the picture needs no emoji font;
    // any other icon stays text.
    let drawn = g.icon.as_deref().and_then(icon_svg);
    let head = match (&g.icon, drawn) {
        (Some(i), None) => format!("{i} {}", g.label),
        _ => g.label.clone(),
    };
    let count = nodes
        .iter()
        .filter(|n| {
            n.groups.contains(&g.id)
                && n.rect.x >= r.x
                && n.rect.x + n.rect.w <= r.x + r.w
                // A wrapped container is one frame per row: each counts its own boxes.
                && n.rect.y >= r.y
                && n.rect.y <= r.y + r.h
        })
        .count();
    let (fill, band, line) = if let Some(color) = &g.color {
        (tint(color, 6), tint(color, 22), color.clone())
    } else {
        let (fill, band, line) = match g.depth % 3 {
            0 => ("#F7F9FB", "#E2E8EF", "#57606A"),
            1 => ("#F2F7FC", "#D6E4F2", "#2B579A"),
            _ => ("#F7F3FB", "#E4DBF0", "#6F42C1"),
        };
        (fill.to_owned(), band.to_owned(), line.to_owned())
    };
    let ink = if g.color.is_some() { "#1B1F24" } else { &line };
    let glyph = drawn.map_or_else(String::new, |(name, body)| {
        format!(
            r#"<g class="ico ico-{name}" transform="translate({} {}) scale(0.875)" fill="none" stroke="{ink}" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">{body}</g>"#,
            r.x + 9,
            r.y + 6
        )
    });
    let badge = format!(
        "{head} {}",
        if count > 0 {
            format!("· {count}")
        } else {
            String::new()
        }
    );
    format!(
        r#"<g class="group d{depth}" data-id="{id}" data-parent="{parent}" data-depth="{depth}" tabindex="0" role="button" aria-label="{label}"><title>{label}</title><rect x="{x}" y="{y}" width="{w}" height="{h}" rx="10" fill="{fill}" stroke="{line}" stroke-width="1.2" stroke-dasharray="7 4"/><rect class="band" x="{bx}" y="{by}" width="{bw}" height="24" rx="8" fill="{band}"/>{glyph}{t}</g>"#,
        id = esc(&g.id),
        parent = esc(g.parent.as_deref().unwrap_or("")),
        depth = g.depth,
        label = esc(&g.label),
        x = r.x,
        y = r.y,
        w = r.w,
        h = r.h,
        bx = r.x + 2,
        by = r.y + 2,
        bw = r.w - 4,
        t = text(
            r.x + if drawn.is_some() { 28 } else { 10 },
            r.y + 18,
            12,
            "700",
            &badge,
            &format!(r#" fill="{ink}""#)
        ),
    )
}

/// A trunk whose branches carry their whole routed line (bands): one path per branch from the source box, the
/// marker where it joins the bus, an arrow down (or up) into the target.
fn routed_trunk(t: &Trunk, vs: &[Vertical<'_>], mut parts: Vec<String>) -> String {
    // A branch that ends level (layers) enters the box from the side: shorten it along x, arrow left or right.
    let level_end = |pts: &[(i32, i32)]| match pts {
        [.., a, b] if a.1 == b.1 => Some(a.0 < b.0),
        _ => None,
    };
    for b in &t.branches {
        let mut pts = b.points.clone();
        let n = pts.len();
        let down = n > 1 && pts[n - 2].1 < pts[n - 1].1;
        match level_end(&pts) {
            Some(right) => pts[n - 1].0 += if right { -8 } else { 8 },
            None if n > 1 => pts[n - 1].1 += if down { -8 } else { 8 },
            None => {}
        }
        let (d, owners) = hop_path(&pts, &t.id, vs);
        parts.push(format!(
            r#"<path data-b="{}" d="{d}" data-hops="{}" stroke-linejoin="round"/>"#,
            esc(&b.id),
            esc(&owners.join(" "))
        ));
    }
    parts.push("</g>".to_owned());
    for b in &t.branches {
        let (Some(&(mx, my)), Some(&(ex, ey))) = (b.points.get(1), b.points.last()) else {
            continue;
        };
        let down = b.points.len() > 1 && b.points[b.points.len() - 2].1 < ey;
        parts.push(format!(r#"<g data-b="{}">"#, esc(&b.id)));
        // A branch that leaves level carries its marker just outside the source box.
        let (mx, my) = match b.points.as_slice() {
            [(ax, ay), (bx, by), ..] if ay == by => (ax + if bx > ax { 16 } else { -16 }, *ay),
            _ => (mx, my),
        };
        parts.push(marker(mx, my, t.mark, &t.color));
        parts.push(match level_end(&b.points) {
            Some(true) => arrow(ex, ey, &t.color),
            Some(false) => arrow_left(ex, ey, &t.color),
            None => arrow_vertical(ex, ey, down, &t.color),
        });
        parts.push("</g>".to_owned());
    }
    parts.push("</g>".to_owned());
    parts.join("")
}

fn trunk(t: &Trunk, vs: &[Vertical<'_>]) -> String {
    let d = dash(t.dotted);
    let targets: Vec<&str> = t.branches.iter().map(|b| b.id.as_str()).collect();
    let mut parts = vec![format!(
        r#"<g class="trunk" data-source="{}" data-to="{}"><g fill="none" stroke="{}" stroke-width="3"{d}>"#,
        esc(&t.id),
        esc(&targets.join(" ")),
        t.color
    )];
    if t.branches.first().is_some_and(|b| !b.points.is_empty()) {
        return routed_trunk(t, vs, parts);
    }
    let (sx, sy, tx) = t.stub;
    parts.push(format!(r#"<path d="M{sx},{sy} H{tx}"/>"#));
    // The spine in pieces between the branch heights, each tagged with the branches that need it, so a selection
    // that hides a branch also hides the spine leading only to it.
    let start = |b: &crate::layout::Branch| b.via.map_or(b.y, |v| v.0);
    let mut ys: Vec<i32> = t.branches.iter().map(start).chain([sy]).collect();
    ys.sort_unstable();
    ys.dedup();
    for w in ys.windows(2) {
        let (p, q) = (w[0], w[1]);
        let needs: Vec<String> = t
            .branches
            .iter()
            .filter(|b| if q > sy { start(b) >= q } else { start(b) <= p })
            .map(|b| esc(&b.id))
            .collect();
        parts.push(format!(
            r#"<path data-b="{}" d="M{},{p} V{q}"/>"#,
            needs.join(" "),
            t.spine.0
        ));
    }
    for b in &t.branches {
        let (y, end) = (b.y, b.x_end - 8);
        let pts = match b.via {
            Some((cy, lx)) => vec![(tx, cy), (lx, cy), (lx, y), (end, y)],
            None => vec![(tx, y), (end, y)],
        };
        let (d, owners) = hop_path(&pts, &t.id, vs);
        parts.push(format!(
            r#"<path data-b="{}" d="{d}" data-hops="{}" stroke-linejoin="round"/>"#,
            esc(&b.id),
            esc(&owners.join(" "))
        ));
    }
    parts.push("</g>".to_owned());
    for b in &t.branches {
        parts.push(format!(r#"<g data-b="{}">"#, esc(&b.id)));
        parts.push(marker(tx, b.via.map_or(b.y, |v| v.0), t.mark, &t.color));
        parts.push(arrow(b.x_end, b.y, &t.color));
        parts.push("</g>".to_owned());
    }
    parts.push("</g>".to_owned());
    parts.join("")
}

/// The texts at the two ends of a line (cardinality): above the line, by the box it touches.
fn cardinalities(e: &PlacedEdge, dir: Dir) -> String {
    let mut out = String::new();
    let (Some(&(sx, sy)), Some(&(ex, ey))) = (e.points.first(), e.points.last()) else {
        return out;
    };
    let ink =
        r##" fill="#24292F" stroke="#FFFFFF" stroke-width="1" paint-order="stroke" class="card""##;
    if !e.from_card.is_empty() {
        let left = e.points.get(1).is_some_and(|p| p.0 < sx);
        let (x, anchor) = if left {
            (sx - 8, "end")
        } else {
            (sx + 8, "start")
        };
        let extra = format!(r#"{ink} text-anchor="{anchor}""#);
        out.push_str(&text(x, sy - 6, 11, "600", &e.from_card, &extra));
    }
    if !e.to_card.is_empty() {
        let (x, y, anchor) = match dir {
            Dir::Left => (ex + 8, ey - 6, "start"),
            Dir::Right => (ex - 8, ey - 6, "end"),
            Dir::Down => (ex + 6, ey - 8, "start"),
            Dir::Up => (ex + 6, ey + 14, "start"),
        };
        let extra = format!(r#"{ink} text-anchor="{anchor}""#);
        out.push_str(&text(x, y, 11, "600", &e.to_card, &extra));
    }
    out
}

/// Where the count badge of a line sits: just past the end of its label (up the lane for a turned one), else on the
/// line, beside the diff badge when there is one.
fn count_spot(e: &PlacedEdge) -> (i32, i32) {
    if e.label.is_empty() {
        let (x, y) = badge_spot(&e.points);
        return (if e.mark.is_some() { x + 20 } else { x }, y);
    }
    let (lx, ly) = e.label_at;
    let past = i32::midpoint(metrics::width(&e.label, 11, false), 12) + 9;
    match e.label_turn {
        crate::layout::LabelTurn::Flat => (lx + past, ly - 4),
        // A pill is level too, and centred on `label_at`.
        crate::layout::LabelTurn::Pill => (lx + past, ly),
        crate::layout::LabelTurn::Up => (lx - 4, ly - past),
    }
}

fn edge(e: &PlacedEdge, vs: &[Vertical<'_>]) -> String {
    let (ex, ey) = e.points.last().copied().unwrap_or((0, 0));
    let (sx, sy) = e.points.first().copied().unwrap_or((0, 0));
    let c = &e.color;
    let dotted = e.color == UNKNOWN_COLOR;
    let style = e
        .style
        .or_else(|| (e.mark == Some(Mark::Removed)).then_some(LineStyle::Dashed));
    let line_dash = style.map_or_else(|| dash(dotted).to_owned(), |s| style_dash(s).to_owned());
    let width = e
        .width
        .map_or_else(|| "2.5".to_owned(), |w| w.clamp(1, 8).to_string());
    let (d, owners) = hop_path(&e.points, &e.from, vs);
    let mut parts = vec![format!(
        r#"<g class="edge" data-from="{}" data-to="{}" data-covered="{}"><path class="ln" d="{d}" data-hops="{}" fill="none" stroke="{c}" stroke-width="{width}" stroke-linejoin="round"{line_dash}/>"#,
        esc(&e.from),
        esc(&e.to),
        u8::from(e.covered),
        esc(&owners.join(" "))
    )];
    if !e.description.is_empty() {
        parts.push(format!("<title>{}</title>", esc(&e.description)));
    }
    parts.push(format!(
        r##"<circle cx="{sx}" cy="{sy}" r="4" fill="{c}" stroke="#FFFFFF" stroke-width="1.5"/>"##
    ));
    for (jx, jy) in &e.joints {
        parts.push(format!(
            r##"<circle cx="{jx}" cy="{jy}" r="3" fill="{c}" stroke="#FFFFFF" stroke-width="1"/>"##
        ));
    }
    let before = e.points.len().checked_sub(2).and_then(|i| e.points.get(i));
    let from_right = before.is_some_and(|p| p.0 > ex);
    let dir = match before {
        Some(&(px, py)) if px == ex && py != ey => {
            if py < ey {
                Dir::Down
            } else {
                Dir::Up
            }
        }
        _ if from_right => Dir::Left,
        _ => Dir::Right,
    };
    parts.push(head(e.arrow, dir, ex, ey, c));
    parts.push(cardinalities(e, dir));
    if !e.label.is_empty() && e.label_turn == crate::layout::LabelTurn::Pill {
        // Centred on `label_at`, the theme's padding on every side of the 11 px text.
        let (lx, ly) = e.label_at;
        let pad = crate::layout::FrameTheme::DEFAULT.label_pad;
        let tall = crate::layout::FrameTheme::DEFAULT.pill_h();
        let wide = metrics::width(&e.label, 11, false) + 2 * pad;
        parts.push(format!(
            r##"<g class="pill"><rect x="{x}" y="{y}" width="{wide}" height="{tall}" rx="{r}" fill="#FFFFFF" stroke="{c}" stroke-width="1.2"{d}/>{t}</g>"##,
            x = lx - wide / 2,
            y = ly - tall / 2,
            r = tall / 2,
            d = dash(dotted),
            t = text(lx, ly + 4, 11, "400", &e.label, r##" text-anchor="middle" fill="#24292F""##),
        ));
    } else if !e.label.is_empty() {
        let (lx, ly) = e.label_at;
        let w = metrics::width(&e.label, 11, false) + 12;
        let turn = if e.label_turn == crate::layout::LabelTurn::Flat {
            String::new()
        } else {
            format!(r#" transform="rotate(-90 {lx} {ly})""#)
        };
        parts.push(format!(
            r##"<g{turn}><rect x="{x}" y="{y}" width="{w}" height="16" rx="8" fill="#FFFFFF" stroke="{c}" stroke-width="1.2"{d}/>{t}</g>"##,
            x = lx - w / 2,
            y = ly - 12,
            d = dash(dotted),
            t = text(lx, ly, 11, "400", &e.label, r##" text-anchor="middle" fill="#24292F""##),
        ));
    }
    if let Some(m) = e.mark {
        let dashed = if m == Mark::Removed {
            r#" stroke-dasharray="8 5""#
        } else {
            ""
        };
        parts.push(format!(
            r#"<path class="diff-halo" d="{d}" fill="none" stroke="{}" stroke-width="7" stroke-opacity="0.35" stroke-linejoin="round"{dashed}/>"#,
            mark_color(m)
        ));
        let (bx, by) = badge_spot(&e.points);
        parts.push(mark_badge(bx, by, m));
    }
    if e.merged > 1 {
        let (bx, by) = count_spot(e);
        parts.push(count_badge(bx, by, e.merged));
    }
    parts.push("</g>".to_owned());
    parts.join("")
}

/// The key cell for an unknown source: a dotted line from the built-in node, or a dotted box border when no such node
/// is drawn.
fn unknown_key(left: i32, cy: i32, as_box: bool, lang: Lang) -> String {
    let mut cell = if as_box {
        format!(
            r#"<rect class="lgu" x="{left}" y="{}" width="44" height="18" rx="3" fill="none" stroke="{UNKNOWN_COLOR}" stroke-width="2"{}/>"#,
            cy - 9,
            dash(true)
        )
    } else {
        legend_line(left, cy, UNKNOWN_COLOR, true)
    };
    let caption = t(lang, "Джерело невідоме");
    cell.push_str(&text(left + 56, cy + 4, 12, "400", &caption, ""));
    cell
}

fn legend_line(x: i32, y: i32, color: &str, dotted: bool) -> String {
    format!(
        r#"<path class="lgl" d="M{x},{y} H{}" stroke="{color}" stroke-width="3" fill="none"{}/>{}"#,
        x + 36,
        dash(dotted),
        arrow(x + 44, y, color)
    )
}

/// The date chips and the format tags rows of the key: a caption, then the chips or tags on the next line.
fn key_chips(parts: &mut Vec<String>, lang: Lang, entry: &KeyEntry, x0: i32, y: i32, max_w: i32) {
    match entry {
        KeyEntry::When => {
            parts.push(text(
                x0,
                y + 12,
                12,
                "400",
                &t(lang, "Коли приходить (під рамкою):"),
                "",
            ));
            let mut cx = x0;
            for w in ["щодня", "по факту", crate::layout::NO_WHEN] {
                let cw = when_chip_width(w, &t(lang, w));
                if cx > x0 && cx + cw > x0 + max_w {
                    break;
                }
                parts.push(when_chip(cx, y + 34, w, &t(lang, w)));
                cx += cw + 6;
            }
        }
        KeyEntry::Formats(tags) => {
            parts.push(text(
                x0,
                y + 12,
                12,
                "400",
                &t(lang, "Формат частини документа:"),
                "",
            ));
            let mut tx = x0;
            for tag in tags {
                let (fill, border, ink) = tag_style(tag);
                let w = metrics::width(tag, 10, true) + 10;
                if tx > x0 && tx + w > x0 + max_w {
                    break;
                }
                let ty = y + 22;
                parts.push(format!(
                    r#"<rect x="{tx}" y="{ty}" width="{w}" height="13" rx="3" fill="{fill}" stroke="{border}"/>"#
                ));
                parts.push(text(
                    tx + 5,
                    ty + 10,
                    10,
                    "700",
                    tag,
                    &format!(r#" fill="{ink}""#),
                ));
                tx += w + 4;
            }
        }
        _ => {}
    }
}

/// The key: one box with only the shapes and lines the picture uses (the same for every orientation).
fn key(l: &Layout) -> String {
    let entries = crate::layout::key_entries(&l.nodes, &l.trunks, &l.edges, &l.key_divisions);
    let cols = crate::layout::small_key_columns(l.width);
    let (top, lang) = (l.key_y, l.lang);
    let mut parts = vec![format!(
        r##"<rect x="30" y="{top}" width="{}" height="{}" rx="6" fill="#F6F8FA" stroke="#8B949E"/>"##,
        l.width - 60,
        l.height - top - 30
    )];
    let cells: Vec<&KeyEntry> = entries.iter().filter(|e| e.wide_height() == 0).collect();
    for (at, entry) in cells.iter().enumerate() {
        let left = 42 + i32::try_from(at % cols).unwrap_or(0) * KEY_ENTRY_W;
        let cy = top + 22 + i32::try_from(at / cols).unwrap_or(0) * KEY_PITCH;
        match entry {
            KeyEntry::Shape(kind, form_at) => {
                let sample = PlacedNode {
                    id: String::new(),
                    shape: *kind,
                    form: l.kind_forms.get(*form_at).copied().flatten(),
                    stereotype: None,
                    lines: Vec::new(),
                    when: None,
                    rect: Rect {
                        x: left,
                        y: cy - 11,
                        w: 44,
                        h: 22,
                    },
                    color: GREY.to_owned(),
                    dotted: false,
                    icon: None,
                    tags: Vec::new(),
                    files: 0,
                    groups: Vec::new(),
                    mark: None,
                    members: Vec::new(),
                };
                let caption = l.kind_legends.get(*form_at).map_or("", String::as_str);
                parts.push(shape(&sample));
                parts.push(text(left + 56, cy + 4, 12, "400", caption, ""));
            }
            KeyEntry::Flow => {
                parts.push(legend_line(left, cy, MIXED, false));
                let caption = if l.trunks.is_empty() {
                    "Стрілка показує напрямок потоку."
                } else {
                    "Потік даних від джерела"
                };
                parts.push(text(left + 56, cy + 4, 12, "400", &t(lang, caption), ""));
            }
            KeyEntry::Unknown | KeyEntry::UnknownBox => {
                parts.push(unknown_key(left, cy, **entry == KeyEntry::UnknownBox, lang));
            }
            KeyEntry::Line(style) => {
                parts.push(format!(
                    r#"<path class="lgl" d="M{left},{cy} H{}" stroke="{MIXED}" stroke-width="3" fill="none"{}/>{}"#,
                    left + 36,
                    style_dash(*style),
                    arrow(left + 44, cy, MIXED)
                ));
                let caption = if *style == LineStyle::Dashed {
                    "Штрихова лінія"
                } else {
                    "Крапкова лінія"
                };
                parts.push(text(left + 56, cy + 4, 12, "400", &t(lang, caption), ""));
            }
            KeyEntry::Kind { word, color, style } => {
                parts.push(format!(
                    r#"<path class="lgl" d="M{left},{cy} H{}" stroke="{color}" stroke-width="3" fill="none"{}/>{}"#,
                    left + 36,
                    style.map_or("", style_dash),
                    arrow(left + 44, cy, color)
                ));
                parts.push(text(left + 56, cy + 4, 12, "400", word, ""));
            }
            KeyEntry::NotCovered => {
                parts.push(legend_line(left, cy, MIXED, true));
                parts.push(text(
                    left + 56,
                    cy + 4,
                    12,
                    "400",
                    &t(lang, "Не покрито"),
                    "",
                ));
            }
            KeyEntry::When | KeyEntry::Formats(_) | KeyEntry::SourceProse => {}
        }
    }
    let grid_rows = i32::try_from(cells.len().div_ceil(cols)).unwrap_or(0);
    key_wide(&mut parts, l, &entries, top + 15 + grid_rows * KEY_PITCH);
    parts.join("")
}

/// The wide rows of the key under the grid, from `wy` down.
fn key_wide(parts: &mut Vec<String>, l: &Layout, entries: &[KeyEntry], mut wy: i32) {
    let lang = l.lang;
    for entry in entries.iter().filter(|e| e.wide_height() > 0) {
        if *entry == KeyEntry::SourceProse {
            for (i, line) in [
                "Колір і значок лінії = джерело,",
                "його видно в рамці зліва;",
                "темна лінія = кілька джерел.",
            ]
            .iter()
            .enumerate()
            {
                parts.push(text(
                    42,
                    wy + 14 + i32::try_from(i).unwrap_or(0) * 16,
                    12,
                    "400",
                    &t(lang, line),
                    "",
                ));
            }
        } else {
            key_chips(parts, lang, entry, 42, wy, l.width - 84);
        }
        wy += entry.wide_height();
    }
}

/// Colours of the dark palette that the contrast test measures: the page, the surface of a label pill and of a box,
/// the text on them and the line colour.
pub(crate) mod dark {
    pub(crate) const BG: &str = "#0F141A";
    pub(crate) const PILL: &str = "#1B222C";
    pub(crate) const PILL_TEXT: &str = "#E6EDF3";
    pub(crate) const INK: &str = "#E6EDF3";
    pub(crate) const LINE: &str = "#A9B4C2";
    pub(crate) const PROGRAM: &str = "#16263B";
    pub(crate) const OPERATION: &str = "#11291B";
    pub(crate) const DATUM: &str = "#33270C";
    pub(crate) const SURFACE: &str = "#1A222C";
}

/// `color` mixed with the dark page colour: `pct` percent colour, the rest page.
fn shade(color: &str, pct: u32) -> String {
    let (page, mix) = (dark::BG, |c: u32, p: u32, pct: u32| {
        (c * pct + p * (100 - pct)) / 100
    });
    let ch = |s: &str, i: usize| {
        let h = s.get(1 + 2 * i..3 + 2 * i)?;
        u32::from_str_radix(h, 16).ok()
    };
    match (ch(color, 0), ch(color, 1), ch(color, 2)) {
        (Some(r), Some(g), Some(b)) if color.len() == 7 => format!(
            "#{:02X}{:02X}{:02X}",
            mix(r, ch(page, 0).unwrap_or(0), pct),
            mix(g, ch(page, 1).unwrap_or(0), pct),
            mix(b, ch(page, 2).unwrap_or(0), pct)
        ),
        _ => color.to_owned(),
    }
}

/// The dark repaint as CSS rules: selector and declarations. A rule beats the colour attributes the picture is drawn
/// with, so the light picture stays as it is and a dark reader gets this on top.
fn dark_rules() -> Vec<(String, String)> {
    let mut rules: Vec<(String, String)> = Vec::new();
    let mut put = |sel: String, decl: String| rules.push((sel, decl));
    let both = |c: &str| (format!(r#"[fill="{c}"]"#), format!(r#"[stroke="{c}"]"#));
    // (light colour, dark colour, repaints fill, repaints stroke)
    let colours: [(&str, &str, bool, bool); 26] = [
        ("#FFFFFF", dark::BG, true, true),
        ("#24292F", dark::LINE, true, true),
        ("#1B1F24", dark::INK, true, true),
        ("#444444", "#9AA7B6", true, true),
        ("#555555", dark::LINE, true, false),
        ("#E6F0FA", dark::PROGRAM, true, false),
        ("#EEF7EA", dark::OPERATION, true, false),
        ("#FFF6DD", dark::DATUM, true, false),
        ("#FFF3D6", dark::DATUM, true, false),
        ("#F2F2F2", "#222A35", true, false),
        ("#F3F4F6", "#1F2630", true, false),
        ("#EEF2F7", "#1F2630", true, false),
        ("#F6F8FA", "#161B22", true, false),
        ("#8B949E", "#4A5568", false, true),
        ("#6B7280", "#8B98A8", true, true),
        ("#374151", "#C9D1D9", true, true),
        ("#B35900", "#F0A050", true, true),
        ("#2B579A", "#7DA9E8", true, true),
        ("#6F42C1", "#A88BEB", true, true),
        ("#57606A", "#8B98A8", false, true),
        ("#F7F9FB", "#141A22", true, false),
        ("#E2E8EF", "#202833", true, false),
        ("#F2F7FC", "#14202E", true, false),
        ("#D6E4F2", "#1E3047", true, false),
        ("#F7F3FB", "#1B1730", true, false),
        ("#E4DBF0", "#2C2547", true, false),
    ];
    for (light, to, fill, stroke) in colours {
        let (f, s) = both(light);
        if fill {
            put(f, format!("fill:{to}"));
        }
        if stroke {
            put(s, format!("stroke:{to}"));
        }
    }
    // The grey text of a group header or a member row is a fill that is also a line colour in the light palette.
    put(
        r##"[fill="#57606A"]"##.to_owned(),
        "fill:#B6C0CC".to_owned(),
    );
    // Format tags: the chip, its border and its text, derived from the light chip colours.
    for tag in [
        "W", "X", "GDoc", "GSheet", "GSlides", "PDF", "PPT", "TXT", "TXT+IMG", "IMG",
    ] {
        let (bg, border, ink) = tag_style(tag);
        put(
            format!(r#"[fill="{bg}"]"#),
            format!("fill:{}", shade(border, 22)),
        );
        put(
            format!(r#"[stroke="{border}"]"#),
            format!("stroke:{}", tint(border, 70)),
        );
        put(
            format!(r#"[fill="{ink}"]"#),
            format!("fill:{}", tint(border, 45)),
        );
    }
    // Specific rules last (and more specific): a box's own white, a label pill, the text of a label.
    put(
        r##".node [fill="#FFFFFF"]"##.to_owned(),
        format!("fill:{}", dark::SURFACE),
    );
    put(
        r##"svg>rect[fill="#FFFFFF"]"##.to_owned(),
        format!("fill:{}", dark::BG),
    );
    put(
        r#".edge rect[height="16"]"#.to_owned(),
        format!("fill:{}", dark::PILL),
    );
    put(
        r##"text[fill="#24292F"]"##.to_owned(),
        format!("fill:{}", dark::INK),
    );
    put(
        r##".edge text[fill="#24292F"]"##.to_owned(),
        format!("fill:{}", dark::PILL_TEXT),
    );
    rules
}

/// The `<style>` element that repaints the picture dark: for [`Theme::Auto`] under `prefers-color-scheme: dark`
/// unless the page says `data-theme="light"`, and under `data-theme="dark"` whatever the system says (the page's
/// own switch); for [`Theme::Dark`] always.
fn dark_style(theme: Theme) -> String {
    let rules = dark_rules();
    let body = |prefix: &str| {
        rules.iter().fold(String::new(), |mut out, (sel, decl)| {
            out.push_str(prefix);
            out.push_str(sel);
            out.push('{');
            out.push_str(decl);
            out.push('}');
            out
        })
    };
    match theme {
        Theme::Light => String::new(),
        Theme::Dark => format!("<style>{}</style>", body("svg ")),
        Theme::Auto => format!(
            "<style>@media (prefers-color-scheme: dark){{{}}}{}</style>",
            body(r#":root:not([data-theme="light"]) "#),
            body(r#":root[data-theme="dark"] "#)
        ),
    }
}

/// [`render`] with the colours of `theme`: `Light` is the plain picture, `Dark` repaints it dark, `Auto` repaints it
/// when the reader's system or the page asks for dark.
#[must_use]
pub fn render_themed(l: &Layout, theme: Theme) -> String {
    let svg = render(l);
    let style = dark_style(theme);
    if style.is_empty() {
        return svg;
    }
    match svg.split_once('>') {
        Some((head, rest)) => format!("{head}>{style}{rest}"),
        None => svg,
    }
}

/// Render the layout as a standalone SVG document.
#[must_use]
pub fn render(l: &Layout) -> String {
    let mut parts = vec![
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}" width="{w}" height="{h}" font-family="{FONT}" role="img" aria-labelledby="svg-title svg-desc">"#,
            w = l.width,
            h = l.height
        ),
        format!("<title id=\"svg-title\">{}</title>", esc(&l.title)),
        format!(
            "<desc id=\"svg-desc\">{}: {}</desc>",
            t(l.lang, "Інформаційна модель, вигляд"),
            esc(&l.view)
        ),
        format!(
            r##"<rect width="{}" height="{}" fill="#FFFFFF"/>"##,
            l.width, l.height
        ),
        text(30, 40, 22, "700", &l.title, ""),
    ];
    for ((head, x), y) in l.col_heads.iter().zip(&l.col_x).zip(&l.col_y) {
        parts.push(text(
            *x,
            *y,
            12,
            "700",
            &t(l.lang, head),
            r##" fill="#555555""##,
        ));
    }
    // Outer frames first, so an inner frame is drawn on top of its parent.
    let mut frames: Vec<&PlacedGroup> = l.groups.iter().collect();
    frames.sort_by_key(|g| g.depth);
    parts.extend(frames.into_iter().map(|g| group(g, &l.nodes)));
    let vs = verticals(l);
    parts.extend(l.edges.iter().map(|e| edge(e, &vs)));
    parts.extend(l.trunks.iter().map(|t| trunk(t, &vs)));
    parts.extend(l.nodes.iter().map(|n| node(n, l)));
    parts.push(key(l));
    if l.nodes.iter().any(|n| n.mark.is_some()) || l.edges.iter().any(|e| e.mark.is_some()) {
        parts.push(mark_legend(l));
    }
    parts.push("</svg>\n".to_owned());
    parts.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Relative luminance of `#RRGGBB` (WCAG 2.x).
    fn luminance(hex: &str) -> f64 {
        let ch = |i: usize| {
            let part = hex.get(1 + 2 * i..3 + 2 * i).expect("hex digits");
            let v = f64::from(u8::from_str_radix(part, 16).expect("hex")) / 255.0;
            if v <= 0.039_28 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.0722_f64.mul_add(ch(2), 0.2126_f64.mul_add(ch(0), 0.7152 * ch(1)))
    }

    fn contrast(a: &str, b: &str) -> f64 {
        let (la, lb) = (luminance(a), luminance(b));
        (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
    }

    #[test]
    fn label_text_has_aa_contrast_on_its_pill_in_both_themes() {
        // Light: the pill is white (see `edge`), its text `#24292F`.
        let light = contrast("#FFFFFF", "#24292F");
        let dark_pair = contrast(dark::PILL, dark::PILL_TEXT);
        assert!(light >= 4.5, "light label contrast {light:.2}");
        assert!(dark_pair >= 4.5, "dark label contrast {dark_pair:.2}");
    }

    #[test]
    fn text_and_lines_have_aa_contrast_on_the_dark_surfaces() {
        for surface in [
            dark::BG,
            dark::PILL,
            dark::SURFACE,
            dark::PROGRAM,
            dark::OPERATION,
            dark::DATUM,
        ] {
            let c = contrast(surface, dark::INK);
            assert!(c >= 4.5, "ink on {surface}: {c:.2}");
        }
        let c = contrast(dark::BG, dark::LINE);
        assert!(c >= 3.0, "line on the page: {c:.2}");
    }

    #[test]
    fn the_rules_repaint_the_pill_and_its_text_with_the_theme_colours() {
        let rules = dark_rules();
        let find = |sel: &str| {
            rules
                .iter()
                .find(|(s, _)| s == sel)
                .map_or_else(String::new, |(_, d)| d.clone())
        };
        assert_eq!(
            find(r#".edge rect[height="16"]"#),
            format!("fill:{}", dark::PILL)
        );
        assert_eq!(
            find(r##".edge text[fill="#24292F"]"##),
            format!("fill:{}", dark::PILL_TEXT)
        );
    }

    #[test]
    fn auto_follows_the_page_and_dark_is_fixed_and_light_is_plain() {
        let text = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../atlas/tests/golden/lib-containers.diagram.yaml"
        ))
        .expect("reads the fixture");
        let m = crate::model::Model::parse(&text).expect("parses");
        let l = crate::layout::layout(&m, crate::model::FULL_VIEW).expect("lays out");
        let light = render_themed(&l, Theme::Light);
        assert_eq!(light, render(&l));
        let auto = render_themed(&l, Theme::Auto);
        assert!(auto.contains("prefers-color-scheme: dark"));
        assert!(auto.contains(r#":root[data-theme="dark"]"#));
        assert!(auto.contains(r#":root:not([data-theme="light"])"#));
        let fixed = render_themed(&l, Theme::Dark);
        assert!(!fixed.contains("prefers-color-scheme") && fixed.contains("<style>svg "));
    }

    #[test]
    fn emoji_icons_become_drawings() {
        for e in [
            "👤",
            "🌐",
            "⚙",
            "🗄",
            "🗄\u{fe0f}",
            "🏢",
            "📄",
            "🗂",
            "📁",
            "▶",
        ] {
            assert!(icon_svg(e).is_some(), "{e}");
        }
        assert!(icon_svg("🦄").is_none());
    }
}
