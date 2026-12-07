//! Several SVGs on one document page: unique ids, an anchor per box, the mark of an inside view, and one copy of the
//! script. The model is a made-up bakery.

#![expect(clippy::unwrap_used, reason = "integration tests may panic")]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

use evocaslab_atlas::load::{self, Workspace};
use evocaslab_atlas::render::{Format, Options, render_view_with};
use evocaslab_atlas_diagram::interactive::{PAGE_SCRIPT, STYLE};

fn put(root: &Path, path: &str, text: &str) {
    let full = root.join(path);
    fs::create_dir_all(full.parent().unwrap()).unwrap();
    fs::write(full, text).unwrap();
}

/// A shop with a kitchen inside, shown twice as boxes (`outside`, `inside`) and once as a flowchart (`baking`).
fn bakery() -> Workspace {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    put(root, "atlas.yaml", "format: atlas/0\nworkspace: b\n");
    for (id, kind, parent, tags) in [
        ("shop", "system", "", ""),
        ("shop.counter", "container", "shop", ""),
        ("shop.kitchen", "container", "shop", ""),
        ("shop.kitchen.oven", "component", "shop.kitchen", ""),
        ("shop.kitchen.mixer", "component", "shop.kitchen", ""),
        ("bake", "component", "", ""),
        ("bake.mix", "component", "bake", "step"),
        ("bake.heat", "component", "bake", "step"),
    ] {
        let mut text = format!("id: {id}\nkind: {kind}\nname: {id}\n");
        if !parent.is_empty() {
            writeln!(text, "parent: {parent}").unwrap();
        }
        if !tags.is_empty() {
            writeln!(text, "tags: [{tags}]").unwrap();
        }
        put(root, &format!("elements/{id}.yaml"), &text);
    }
    for (from, to) in [
        ("shop.counter", "shop.kitchen"),
        ("shop.kitchen.mixer", "shop.kitchen.oven"),
        ("bake.mix", "bake.heat"),
    ] {
        let id = format!("{from}--feeds--{to}");
        put(
            root,
            &format!("relations/{id}.yaml"),
            &format!("id: {id}\nfrom: {from}\nto: {to}\n"),
        );
    }
    for (view, parent) in [
        ("outside", "shop"),
        ("inside", "shop.kitchen"),
        ("baking", "bake"),
    ] {
        put(
            root,
            &format!("views/{view}.yaml"),
            &format!("id: {view}\ntitle: {view}\ninclude: [\"parent = {parent}\"]\n"),
        );
    }
    load::load(root).unwrap().0
}

fn svg(ws: &Workspace, view: &str, id_prefix: Option<&str>, interactive: bool) -> String {
    let options = Options {
        id_prefix: id_prefix.map(str::to_owned),
        interactive,
        ..Options::default()
    };
    render_view_with(ws, view, Format::Svg, &options).unwrap().0
}

fn ids(svg: &str) -> Vec<&str> {
    svg.split(" id=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect()
}

/// `svg` without its `element`s, as a document that writes the style and script once does.
fn without(mut svg: String, element: &str) -> String {
    while let Some((head, rest)) = svg.split_once(&format!("<{element}"))
        && let Some((_, tail)) = rest.split_once(&format!("</{element}>"))
    {
        svg = format!("{head}{tail}");
    }
    svg
}

/// The three pictures as a document holds them: marked, drawn with the hooks, the per-SVG script removed.
fn embedded(ws: &Workspace) -> Vec<String> {
    ["outside", "inside", "baking"]
        .into_iter()
        .map(|view| without(svg(ws, view, Some(""), true), "script"))
        .collect()
}

#[test]
fn three_views_on_one_page_repeat_no_id() {
    let ws = bakery();
    let all = embedded(&ws);
    let found: Vec<&str> = all.iter().flat_map(|s| ids(s)).collect();
    let unique: BTreeSet<&str> = found.iter().copied().collect();
    assert_eq!(found.len(), unique.len(), "{found:?}");
    for (picture, view) in all.iter().zip(["outside", "inside", "baking"]) {
        assert!(picture.starts_with(&format!("<svg data-atlas=\"{view}\" ")));
        assert!(
            ids(picture).iter().all(|id| id.starts_with(view)),
            "{:?}",
            ids(picture)
        );
    }
    assert!(all[0].contains("aria-labelledby=\"outside-title outside-desc\""));
}

#[test]
fn each_box_has_an_anchor_and_a_box_with_an_inside_names_the_view() {
    let ws = bakery();
    let all = embedded(&ws);
    assert!(all[0].contains("<g id=\"outside/shop.counter\" class=\"node\""));
    assert!(
        all[0].contains("<g id=\"outside/shop.kitchen\" data-atlas-view=\"inside\" class=\"node\""),
        "{}",
        all[0]
    );
    assert!(all[2].contains("id=\"baking/bake.mix\""));
    assert_eq!(all[0].matches("data-atlas-view").count(), 1);
    // A flowchart without the interactive hooks has its anchors too.
    assert!(svg(&ws, "baking", Some(""), false).contains("id=\"baking/bake.mix\""));
    let own = svg(&ws, "inside", Some("dg"), false);
    assert!(own.contains("id=\"dg/shop.kitchen.oven\""));
    assert!(
        !own.contains("data-atlas-view"),
        "a view is not its own inside"
    );
}

#[test]
fn without_the_flag_nothing_is_marked() {
    let ws = bakery();
    for view in ["outside", "baking"] {
        let plain = svg(&ws, view, None, true);
        assert!(!plain.contains("data-atlas=") && !plain.contains("data-atlas-view"));
        assert!(!plain.contains(&format!("id=\"{view}/")));
    }
}

#[test]
fn a_prefix_that_would_break_the_markup_is_refused() {
    let ws = bakery();
    let options = Options {
        id_prefix: Some("two words".to_owned()),
        ..Options::default()
    };
    let error = render_view_with(&ws, "outside", Format::Svg, &options).unwrap_err();
    assert!(error.contains("id prefix `two words`"), "{error}");
}

/// Runs in the page after the page script: hovers and pins a box in each picture and writes what lit up.
const PROBE: &str = r#"
var svgs = Array.prototype.slice.call(document.querySelectorAll("svg[data-atlas]"));
var lit = function () {
  return svgs.map(function (s) { return s.classList.contains("atlas-dim") ? 1 : 0; }).join("");
};
var pinned = function () {
  return svgs.map(function (s) { return s.classList.contains("atlas-pinned") ? 1 : 0; }).join("");
};
var report = [];
svgs.forEach(function (s) {
  var box = s.querySelector(".atlas-node");
  var fire = function (type) { box.dispatchEvent(new MouseEvent(type, { bubbles: true })); };
  fire("mouseover");
  report.push("hover=" + lit());
  fire("mouseout");
  fire("click");
  report.push("pin=" + pinned());
  fire("click");
});
document.body.setAttribute("data-report", report.join(" "));
"#;

/// `just q-browser` runs this with a real browser: `ATLAS_BROWSER` is its binary, `ATLAS_BROWSER_DIR` a folder it may
/// read (a snap browser reads no hidden folder).
#[test]
#[ignore = "needs a browser: just q-browser"]
fn one_page_script_runs_three_pictures_apart() {
    let browser = std::env::var("ATLAS_BROWSER").unwrap();
    let dir = std::env::var("ATLAS_BROWSER_DIR")
        .unwrap_or_else(|_| env!("CARGO_TARGET_TMPDIR").to_owned());
    fs::create_dir_all(&dir).unwrap();
    let ws = bakery();
    let page = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><style>{STYLE}</style></head><body>{}\
         <script>{}</script><script>{PROBE}</script></body></html>",
        embedded(&ws).concat(),
        PAGE_SCRIPT.as_str()
    );
    let path = Path::new(&dir).join("atlas-embed.html");
    fs::write(&path, page).unwrap();
    // bulwark:ignore rust-command-dynamic the developer's own browser, named by their own environment, no shell
    let out = Command::new(browser)
        .args(["--headless", "--disable-gpu", "--no-sandbox", "--dump-dom"])
        .arg(format!("file://{}", path.display()))
        .output()
        .unwrap();
    let dom = String::from_utf8_lossy(&out.stdout);
    let report = dom
        .split("data-report=\"")
        .nth(1)
        .and_then(|r| r.split('"').next())
        .unwrap_or_else(|| panic!("no report: {}", String::from_utf8_lossy(&out.stderr)));
    assert_eq!(
        report,
        "hover=100 pin=100 hover=010 pin=010 hover=001 pin=001"
    );
}
