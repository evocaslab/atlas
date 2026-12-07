//! Line icons drawn as inline SVG (16 x 16, stroked in the current colour), so the page needs no emoji font: without
//! one (headless Chromium, many Linux machines, some phones) an emoji renders as an empty box.

/// Name and SVG body of every icon. The box icons (person, globe, gear, database) also stand for the emoji a model
/// names for a box (`svg::icon_svg`).
pub const ICONS: &[(&str, &str)] = &[
    (
        "person",
        r#"<circle cx="8" cy="5" r="3"/><path d="M2.5 14.5c0-3.2 2.5-5 5.5-5s5.5 1.8 5.5 5"/>"#,
    ),
    (
        "globe",
        r#"<circle cx="8" cy="8" r="6.5"/><ellipse cx="8" cy="8" rx="3" ry="6.5"/><path d="M1.5 8h13M2.4 4.6h11.2M2.4 11.4h11.2"/>"#,
    ),
    (
        "gear",
        r#"<circle cx="8" cy="8" r="2.4"/><circle cx="8" cy="8" r="4.6"/><path d="M8 1.2v2.2M8 12.6v2.2M1.2 8h2.2M12.6 8h2.2M3.2 3.2l1.5 1.5M11.3 11.3l1.5 1.5M12.8 3.2l-1.5 1.5M4.7 11.3l-1.5 1.5"/>"#,
    ),
    (
        "database",
        r#"<ellipse cx="8" cy="3.5" rx="5.5" ry="2"/><path d="M2.5 3.5v9c0 1.1 2.5 2 5.5 2s5.5-.9 5.5-2v-9M2.5 8c0 1.1 2.5 2 5.5 2s5.5-.9 5.5-2"/>"#,
    ),
    (
        "half",
        r#"<circle cx="8" cy="8" r="6"/><path d="M8 2a6 6 0 0 1 0 12z" fill="currentColor"/>"#,
    ),
    (
        "sun",
        r#"<circle cx="8" cy="8" r="3"/><path d="M8 1v2M8 13v2M1 8h2M13 8h2M3 3l1.4 1.4M11.6 11.6L13 13M13 3l-1.4 1.4M4.4 11.6L3 13"/>"#,
    ),
    (
        "moon",
        r#"<path d="M13.5 10A6 6 0 0 1 6 2.5a6 6 0 1 0 7.5 7.5z"/>"#,
    ),
    (
        "canvas",
        r#"<rect x="1.5" y="2.5" width="13" height="11" rx="1.5"/><circle cx="5.5" cy="6" r="1.3"/><path d="M1.5 12l4-4 3 3 2-2 4 4"/>"#,
    ),
    (
        "expand",
        r#"<path d="M2 6V2h4M10 2h4v4M14 10v4h-4M6 14H2v-4"/>"#,
    ),
    (
        "link",
        r#"<path d="M7 9a3 3 0 0 0 4.2 0l2.3-2.3a3 3 0 0 0-4.2-4.2L8.2 3.6M9 7a3 3 0 0 0-4.2 0L2.5 9.3a3 3 0 0 0 4.2 4.2l1.1-1.1"/>"#,
    ),
    (
        "play",
        r#"<path d="M4.5 2.5v11l9-5.5z" fill="currentColor"/>"#,
    ),
    (
        "pause",
        r#"<path d="M5 2.5v11M11 2.5v11" stroke-width="2.6"/>"#,
    ),
    (
        "book",
        r#"<path d="M8 4c-1.5-1.3-3.7-1.8-6.5-1.5v10c2.8-.3 5 .2 6.5 1.5 1.5-1.3 3.7-1.8 6.5-1.5v-10C11.7 2.2 9.5 2.7 8 4zM8 4v10"/>"#,
    ),
    (
        "clip",
        r#"<path d="M13.5 7.5l-5.6 5.6a3.4 3.4 0 0 1-4.8-4.8l5.8-5.8a2.3 2.3 0 0 1 3.2 3.2L6.4 11.4a1.1 1.1 0 0 1-1.6-1.6L10 4.6"/>"#,
    ),
    (
        "clock",
        r#"<circle cx="8" cy="8.5" r="5.8"/><path d="M8 5.5v3l2 1.5M6.5 1.2h3"/>"#,
    ),
    (
        "page",
        r#"<path d="M3.5 1.5h6l3 3v10h-9zM9.5 1.5v3h3M5.5 8h5M5.5 11h5"/>"#,
    ),
    (
        "note",
        r#"<path d="M3 1.5h10v13H3zM5.5 5h5M5.5 8h5M5.5 11h3"/>"#,
    ),
    (
        "building",
        r#"<path d="M2.5 14.5V2.5h7v12M9.5 6.5h4v8M1 14.5h14M4.5 5h2M4.5 8h2M4.5 11h2M11.5 9h0M11.5 12h0"/>"#,
    ),
    (
        "folder",
        r#"<path d="M1.5 4V13h13V5.5H8L6.5 3.5h-5zM1.5 7h13"/>"#,
    ),
    ("bolt", r#"<path d="M9.5 1.5L3.5 9h4l-1 5.5 6-7.5h-4z"/>"#),
    (
        "question",
        r#"<circle cx="8" cy="8" r="6.5"/><path d="M6 6.2a2 2 0 1 1 2.8 1.8c-.5.3-.8.7-.8 1.3v.4M8 11.6v.1"/>"#,
    ),
    (
        "refresh",
        r#"<path d="M13.5 8a5.5 5.5 0 1 1-1.6-3.9M13.5 2v3.5H10"/>"#,
    ),
    ("check", r#"<path d="M3 8.5l3.5 3.5L13 4.5"/>"#),
    ("cross", r#"<path d="M4 4l8 8M12 4l-8 8"/>"#),
    (
        "upload",
        r#"<path d="M8 11V3M4.5 6.5L8 3l3.5 3.5M3 13.5h10"/>"#,
    ),
    ("merge", r#"<path d="M4 3v10M12 3v1.5c0 3-8 2.5-8 5.5"/>"#),
    (
        "tag",
        r#"<path d="M2.5 2.5h5l6 6-5 5-6-6z"/><circle cx="5.5" cy="5.5" r="1"/>"#,
    ),
    (
        "pencil",
        r#"<path d="M3 13l1-3.5L11 2.5 13.5 5 6.5 12zM9.5 4L12 6.5"/>"#,
    ),
];

/// The body of the named icon.
#[must_use]
pub fn body(name: &str) -> Option<&'static str> {
    ICONS.iter().find(|(n, _)| *n == name).map(|(_, b)| *b)
}

/// The drawn icon a model means by `value`: its name, or an emoji that stands for it.
#[must_use]
pub fn resolve(value: &str) -> Option<&'static str> {
    ICONS
        .iter()
        .map(|(n, _)| *n)
        .find(|n| *n == value)
        .or_else(|| crate::svg::icon_name(value))
}

/// The inline `<svg>` of the named icon for HTML text: one em square, the text's colour, hidden from screen readers
/// (the button's text or label names it). An unknown name draws nothing (the unit test checks the template's names).
#[must_use]
pub fn inline(name: &str) -> String {
    let b = body(name).unwrap_or_default();
    format!(
        r#"<svg class="ic" viewBox="0 0 16 16" aria-hidden="true" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">{b}</svg>"#
    )
}

/// The icons as a JSON object (name to body) for the page script.
#[must_use]
pub fn json() -> String {
    let map: serde_json::Map<String, serde_json::Value> = ICONS
        .iter()
        .map(|(n, b)| ((*n).to_owned(), serde_json::Value::String((*b).to_owned())))
        .collect();
    serde_json::Value::Object(map)
        .to_string()
        .replace('<', "\\u003c")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_unique_and_bodies_are_plain_svg() {
        let mut names: Vec<&str> = ICONS.iter().map(|(n, _)| *n).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), ICONS.len());
        for (n, b) in ICONS {
            assert!(!b.contains("script") && !b.contains(" on"), "{n}: {b}");
            assert!(inline(n).starts_with("<svg class=\"ic\""));
        }
    }

    #[test]
    fn the_page_and_the_box_icons_are_all_drawn() {
        let used = [
            "half", "sun", "moon", "globe", "canvas", "expand", "link", "play", "pause", "book",
            "clip", "refresh", "clock", "page", "note", "bolt", "question", "building", "folder",
            "person", "gear", "database",
        ];
        for n in used {
            assert!(body(n).is_some(), "{n}");
        }
    }
}
