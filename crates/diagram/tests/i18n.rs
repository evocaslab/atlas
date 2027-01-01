//! The page controls are written in English; `i18n.js` holds the `UK` dictionary (English to Ukrainian) and its
//! `UKF` fragments. These tests read the dictionary from the script source: it still covers every pair of the former
//! `EN` dictionary (`fixtures/i18n-former-en.json`, Ukrainian to English, as it stood before the flip), and every
//! control text in the page markup has a Ukrainian entry.
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use evocaslab_atlas_diagram::html::{self, Documents};
use evocaslab_atlas_diagram::model::Model;
use evocaslab_atlas_diagram::{layout, svg};

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

/// The JS double-quoted string literals in `text`, unescaped (`\n`, `\"`, `\\`, `\'`).
fn literals(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut s = String::new();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => match chars.next() {
                    Some('n') => s.push('\n'),
                    Some(o) => s.push(o),
                    None => {}
                },
                o => s.push(o),
            }
        }
        out.push(s);
    }
    out
}

/// (from, to) text pairs.
type Pairs = Vec<(String, String)>;

/// Pairs of consecutive literals between `start` and `end` in the script.
fn pairs(script: &str, start: &str, end: &str) -> Pairs {
    let from = script.find(start).unwrap() + start.len();
    let to = from + script.get(from..).unwrap().find(end).unwrap();
    let lits = literals(script.get(from..to).unwrap());
    assert_eq!(lits.len() % 2, 0, "{start}: an odd number of strings");
    lits.chunks(2)
        .map(|p| (p[0].clone(), p[1].clone()))
        .collect()
}

struct Dictionary {
    whole: HashMap<String, String>,
    fragments: Vec<(String, String)>,
}

fn dictionary() -> Dictionary {
    let script = read(&manifest().join("src/i18n.js"));
    let whole_pairs = pairs(&script, "{const UK={", "};\n");
    let whole: HashMap<String, String> = whole_pairs.iter().cloned().collect();
    assert_eq!(whole.len(), whole_pairs.len(), "a key appears twice in UK");
    Dictionary {
        whole,
        fragments: pairs(&script, "const UKF=[", "];\n"),
    }
}

/// The former `EN` dictionary: (Ukrainian, English) pairs, whole strings and fragments.
fn former() -> (Pairs, Pairs) {
    let v: serde_json::Value = serde_json::from_str(&read(
        &manifest().join("tests/fixtures/i18n-former-en.json"),
    ))
    .unwrap();
    let list = |k: &str| -> Vec<(String, String)> {
        v[k].as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p[0].as_str().unwrap().to_owned(),
                    p[1].as_str().unwrap().to_owned(),
                )
            })
            .collect()
    };
    (list("whole"), list("fragments"))
}

/// Two Ukrainian spellings that shared one English text: `UK` keeps one of them.
const MERGED: [(&str, &str); 2] = [("Іконка", "Icon"), ("З’єднати", "Connect")];

/// Former texts the page no longer says: fragments of strings the flip rewrote (the English text is no longer glued
/// from these pieces), and the drop message from when a source could take a file.
const RETIRED: [&str; 3] = [
    "Тут збігається ",
    " ліній: натисніть, щоб обрати",
    "Киньте файл на рамку або джерело.",
];

#[test]
fn every_former_en_pair_has_its_uk_entry() {
    let d = dictionary();
    let (whole, fragments) = former();
    for (uk, en) in &whole {
        if RETIRED.contains(&uk.as_str()) {
            continue;
        }
        let got = d.whole.get(en);
        assert!(got.is_some(), "no UK entry for {en:?} (was {uk:?})");
        if MERGED.contains(&(uk.as_str(), en.as_str())) {
            // The kept spelling is another former key with the same English text.
            assert!(
                whole
                    .iter()
                    .any(|(u, e)| e == en && Some(u) == got && u != uk),
                "{en:?}"
            );
        } else {
            assert_eq!(got, Some(uk), "UK[{en:?}]");
        }
    }
    for (uk, en) in &fragments {
        if RETIRED.contains(&uk.as_str()) {
            continue;
        }
        assert!(
            d.fragments.iter().any(|(e, u)| e == en && u == uk),
            "no UKF fragment {en:?} -> {uk:?}"
        );
    }
    // And the other way: every former Ukrainian text is still what some English entry turns into.
    let values: Vec<&String> = d
        .whole
        .values()
        .chain(d.fragments.iter().map(|(_, u)| u))
        .collect();
    for (uk, en) in whole.iter().chain(&fragments) {
        if MERGED.contains(&(uk.as_str(), en.as_str())) || RETIRED.contains(&uk.as_str()) {
            continue;
        }
        assert!(values.contains(&uk), "{uk:?} is no longer produced");
    }
}

fn page(lang: &str) -> String {
    let text = read(&manifest().join("tests/fixtures/model.diagram.yaml"));
    let m = Model::parse(&format!("{lang}{text}")).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    html::page(&m, &l, &svg::render(&l), Documents::All)
}

/// The static markup of the page controls: the toolbar to the canvas, and the panels after it.
fn controls(page: &str) -> String {
    let body = page.split_once("<body>").unwrap().1;
    let (bar, rest) = body.split_once("<main>").unwrap();
    let after = rest.split_once("<div id=\"tbl\"").unwrap().1;
    let after = after.split_once("<script>").unwrap().0;
    format!("{bar}<div id=\"tbl\"{after}")
}

/// Text nodes and `title`, `aria-label`, `placeholder` values of `markup` (no SVG icons: their tags hold no text).
fn texts(markup: &str) -> Vec<String> {
    let mut out = Vec::new();
    for chunk in markup.split('<').skip(1) {
        let (tag, text) = chunk.split_once('>').unwrap_or((chunk, ""));
        for attr in ["title", "aria-label", "placeholder"] {
            if let Some(v) = tag.split(&format!(" {attr}=\"")).nth(1) {
                out.push(v.split('"').next().unwrap().to_owned());
            }
        }
        out.push(text.to_owned());
    }
    out.into_iter()
        .map(|t| t.trim().to_owned())
        .filter(|t| t.chars().any(|c| c.is_ascii_alphabetic()))
        .collect()
}

/// Texts the same in both languages: format names, the language switch, the page's title placeholder.
const NEUTRAL: [&str; 4] = ["SVG", "PNG", "YAML", "EN"];

#[test]
fn golden_page_holds_english_control_text_in_the_markup() {
    let golden = read(&manifest().join("tests/fixtures/golden-page.html"));
    let markup = controls(&golden);
    for want in [
        "aria-label=\"Zoom, filters and containers\"",
        ">Search <input",
        "placeholder=\"name\"",
        "title=\"Copy a link to this view\"",
        "<b>Click a box</b>, to pin its whole path",
    ] {
        assert!(markup.contains(want), "{want}");
    }
    let cyrillic: Vec<String> = texts(&markup)
        .into_iter()
        .filter(|t| t.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)))
        .collect();
    assert_eq!(
        cyrillic,
        ["Language / Мова"],
        "only the bilingual language switch"
    );
}

#[test]
fn the_ukrainian_pass_covers_every_control_text_of_the_markup() {
    let d = dictionary();
    for lang in ["", "lang: uk\n"] {
        let markup = controls(&page(lang));
        for t in texts(&markup) {
            if NEUTRAL.contains(&t.as_str()) || t.starts_with("View:") {
                continue;
            }
            let whole = d.whole.contains_key(&t);
            let glued = d.fragments.iter().any(|(e, _)| t.contains(e.as_str()));
            assert!(whole || glued, "{lang:?}: no Ukrainian for {t:?}");
        }
    }
}

/// `tr(text, D.uk)` from `i18n.js` over `texts` in node; `None` when node is not installed.
#[expect(clippy::print_stdout, reason = "says why a node test was skipped")]
fn node_translate(texts: &[String]) -> Option<Vec<String>> {
    let script = read(&manifest().join("src/i18n.js"));
    let dict = script
        .get(script.find("{const UK=").unwrap() + 1..script.find("const LK=").unwrap())
        .unwrap();
    let tr = script
        .get(script.find("const tr=").unwrap()..script.find("/* a pass over roots()").unwrap())
        .unwrap();
    let js = format!(
        "{dict}\n{tr}\nconsole.log(JSON.stringify({}.map(s=>tr(s,D.uk))))",
        serde_json::to_string(texts).unwrap()
    );
    let Ok(out) = Command::new("node").arg("-e").arg(js).output() else {
        println!("skipped: node is not installed");
        return None;
    };
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(serde_json::from_slice(&out.stdout).unwrap())
}

#[test]
fn golden_page_uk_shows_ukrainian_after_the_pass() {
    let golden = read(&manifest().join("tests/fixtures/golden-page-uk.html"));
    let texts: Vec<String> = texts(&controls(&golden))
        .into_iter()
        .filter(|t| !NEUTRAL.contains(&t.as_str()))
        .collect();
    assert!(texts.len() > 40, "{} control texts", texts.len());
    let Some(done) = node_translate(&texts) else {
        return;
    };
    for (en, uk) in texts.iter().zip(&done) {
        assert!(
            uk.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)),
            "{en:?} stays {uk:?}"
        );
    }
    assert!(done.contains(&"Масштаб, фільтри й контейнери".to_owned()));
}

/// The language button is skipped by the pass (its text is a language code), so the script asks `tr` for its name.
#[test]
fn the_names_of_symbol_buttons_follow_the_page_language() {
    let script = read(&manifest().join("src/i18n.js"));
    assert_eq!(script.matches("wlN()").count(), 2, "on both switches");
    let names = [
        "Canvas language: as the app",
        "Canvas language: UK",
        "Canvas language: EN",
        "Layout warnings: 3",
        "Undo the last YAML change",
        "Redo the last YAML change",
    ];
    let Some(done) = node_translate(&names.map(str::to_owned)) else {
        return;
    };
    assert_eq!(
        done,
        [
            "Мова полотна: як у застосунку",
            "Мова полотна: UK",
            "Мова полотна: EN",
            "Попередження розкладки: 3",
            "Скасувати останню зміну YAML",
            "Повернути останню зміну YAML",
        ]
    );
}

#[test]
fn a_ukrainian_model_starts_the_page_in_ukrainian_and_english_needs_no_pass() {
    let script = read(&manifest().join("src/i18n.js"));
    // The page language defaults to the model's; only Ukrainian runs the pass over the controls.
    assert!(script.contains("let L=(I._model||{}).lang===\"uk\"?\"uk\":\"en\""));
    assert!(script.contains("l=>l===\"uk\"),wsT="));
    let golden = read(&manifest().join("tests/fixtures/golden-page-uk.html"));
    assert!(golden.contains("\"lang\":\"uk\""));
    assert!(golden.contains("\"Zoom, filters and containers\":\"Масштаб, фільтри й контейнери\""));
}

#[test]
fn attachment_link_input_names_have_ukrainian_entries() {
    let d = dictionary();
    let name = d.whole.get("Link name").map(String::as_str);
    let url = d.whole.get("Link URL").map(String::as_str);
    assert_eq!(name, Some("Назва посилання"));
    assert_eq!(url, Some("Адреса посилання"));
}
