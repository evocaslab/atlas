//! Boxes of an embedded SVG as links, and their tags for the page's own CSS. The model is a made-up garden.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use rstest::rstest;
use std::fs;
use std::path::Path;

use evocaslab_atlas::load::{self, Workspace};
use evocaslab_atlas::render::{Format, Options, render_view_with};

fn put(root: &Path, path: &str, text: &str) {
    let full = root.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, text).unwrap();
}

/// Dig, plant, rest: the first has a page per language, the second only an English one, the third none.
/// `target` is the English page of the first.
fn garden(target: &str) -> Workspace {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(root, "atlas.yaml", "format: atlas/0\nworkspace: g\n");
    for (id, rest) in [
        (
            "dig",
            format!(
                "tags: [step, 'say \"hi\"']\nlinks:\n  - {{kind: page-en, ref: '{target}'}}\n  - {{kind: page-uk, ref: dig.uk.html}}\n"
            ),
        ),
        (
            "plant",
            "tags: [step]\nlinks: [{kind: page-en, ref: plant.html}]\n".to_owned(),
        ),
        ("rest", String::new()),
    ] {
        put(
            root,
            &format!("elements/{id}.yaml"),
            &format!("id: {id}\nkind: component\nname: {id}\n{rest}"),
        );
    }
    for (from, to) in [("dig", "plant"), ("plant", "rest")] {
        let id = format!("{from}--before--{to}");
        put(
            root,
            &format!("relations/{id}.yaml"),
            &format!("id: {id}\nfrom: {from}\nto: {to}\n"),
        );
    }
    for (view, style) in [("flow", "flow"), ("boxes", "c4")] {
        put(
            root,
            &format!("views/{view}.yaml"),
            &format!(
                "id: {view}\ntitle: {view}\nstyle: {style}\ninclude: [\"kind = component\"]\n"
            ),
        );
    }
    load::load(root).unwrap().0
}

/// The view as SVG, or the text of the error.
fn draw(
    ws: &Workspace,
    view: &str,
    prefix: Option<&str>,
    links: Option<&str>,
) -> Result<String, String> {
    let options = Options {
        id_prefix: prefix.map(str::to_owned),
        links: links.map(str::to_owned),
        ..Options::default()
    };
    render_view_with(ws, view, Format::Svg, &options).map(|(svg, _)| svg)
}

#[test]
fn a_linked_box_is_a_link_and_no_button() {
    let ws = garden("dig.html?a=1&b=2");
    for view in ["flow", "boxes"] {
        let svg = draw(&ws, view, Some("p"), Some("page-en")).unwrap();
        assert!(
            svg.contains("><a href=\"dig.html?a=1&amp;b=2\">"),
            "{view}: {svg}"
        );
        assert!(svg.contains("><a href=\"plant.html\">"), "{view}: {svg}");
        assert_eq!(svg.matches("<a href=").count(), 2, "{view}");
        assert_eq!(svg.matches("</a></g>").count(), 2, "{view}");
        for id in ["dig", "plant"] {
            let (_, rest) = svg.split_once(&format!("<g id=\"p/{id}\"")).unwrap();
            let (tag, _) = rest.split_once('>').unwrap();
            assert!(!tag.contains("role=\"button\""), "{view}: {tag}");
            assert!(!tag.contains("tabindex"), "{view}: {tag}");
        }
        // The inside of an image is hidden from a screen reader, so a picture with links is a group.
        assert!(!svg.contains("role=\"img\""), "{view}");
        assert!(svg.contains("role=\"group\""), "{view}");
    }
}

#[test]
fn one_kind_of_link_per_language() {
    let svg = draw(&garden("dig.html"), "flow", Some("p"), Some("page-uk")).unwrap();
    assert!(svg.contains("<a href=\"dig.uk.html\">"), "{svg}");
    assert_eq!(svg.matches("<a href=").count(), 1);
}

#[test]
fn a_picture_without_links_stays_an_image() {
    let ws = garden("dig.html");
    let plain = draw(&ws, "flow", Some("p"), None).unwrap();
    assert!(!plain.contains("<a href="));
    assert!(plain.contains("role=\"img\""));
    let none = draw(&ws, "flow", Some("p"), Some("nothing")).unwrap();
    assert_eq!(none, plain);
}

#[rstest]
#[case::javascript("javascript:x()")]
#[case::mixed_case("JavaScript:x()")]
#[case::leading_space(" javascript:x()")]
#[case::data_url("data:text/html,x")]
fn a_target_that_runs_a_script_is_refused(#[case] bad: &str) {
    let error = draw(&garden(bad), "flow", Some("p"), Some("page-en")).unwrap_err();
    assert!(
        error.contains("neither relative nor http"),
        "{bad}: {error}"
    );
}

#[rstest]
#[case::colon_in_a_path("a/b:c.html")]
#[case::colon_in_a_query("?q=a:b")]
#[case::colon_in_a_fragment("#a:b")]
#[case::https("https://example.org/a")]
#[case::mailto("mailto:a@example.org")]
fn a_relative_or_web_target_is_accepted(#[case] good: &str) {
    assert!(
        draw(&garden(good), "flow", Some("p"), Some("page-en")).is_ok(),
        "{good}"
    );
}

#[test]
fn links_need_a_prefix() {
    let error = draw(&garden("dig.html"), "flow", None, Some("page-en")).unwrap_err();
    assert!(error.contains("links need an id prefix"), "{error}");
}

#[test]
fn tags_stand_on_the_boxes_of_a_marked_picture_only() {
    let ws = garden("dig.html");
    let marked = draw(&ws, "flow", Some("p"), None).unwrap();
    assert!(
        marked.contains("data-atlas-tags=\"step say &quot;hi&quot;\""),
        "{marked}"
    );
    assert_eq!(marked.matches("data-atlas-tags=").count(), 2);
    let plain = draw(&ws, "flow", None, None).unwrap();
    assert!(!plain.contains("data-atlas-tags"));
}
