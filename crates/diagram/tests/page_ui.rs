//! The interactive page's chrome: lineage-only controls show only for a lineage model, the icons are drawn (no emoji
//! font needed) and a description's `code` and **bold** render as such, with everything else kept as plain text.
#![expect(clippy::unwrap_used, reason = "test helpers")]

use std::process::{Command, Stdio};

use evocaslab_atlas_diagram::html::{self, Documents};
use evocaslab_atlas_diagram::model::Model;
use evocaslab_atlas_diagram::{layout, svg};

/// A lineage model: one source feeding a document and a datum.
const LINEAGE: &str = r##"
title: "T"
nodes:
  - {id: s, kind: source, label: "S", color: "#E69F00"}
  - {id: d, kind: document, role: collector, label: "D", sources: [s]}
  - {id: t, kind: datum, role: collector, label: "Tbl", sources: [s]}
"##;

/// A structure model (no sources), like a database view: two tables, one with a drawn icon and a marked-up detail.
const STRUCTURE: &str = r#"
title: "T"
default_when: false
nodes:
  - {id: t, kind: datum, role: collector, label: "Tbl", icon: "🗄️", detail: "Points here with a `*_by_id` stamp, **always**."}
  - {id: u, kind: datum, role: collector, label: "Other"}
edges:
  - {from: u, to: t, label: "x"}
"#;

fn page(text: &str) -> String {
    let m = Model::parse(text).unwrap();
    let l = layout::layout(&m, "full").unwrap();
    html::page(&m, &l, &svg::render(&l), Documents::All)
}

/// The opening tag of the element with this id.
fn tag<'a>(page: &'a str, id: &str) -> &'a str {
    let at = page.find(&format!("id=\"{id}\"")).unwrap();
    let start = page.get(..at).unwrap().rfind('<').unwrap();
    let end = at + page.get(at..).unwrap().find('>').unwrap();
    page.get(start..=end).unwrap()
}

#[test]
fn structure_model_hides_the_lineage_controls() {
    let p = page(STRUCTURE);
    assert!(
        p.contains("\"lineage\":false"),
        "the panel knows the model has no lineage"
    );
    assert!(
        tag(&p, "fdl").contains(" hidden"),
        "source filter: {}",
        tag(&p, "fdl")
    );
    assert!(
        tag(&p, "ff").contains(" hidden"),
        "flow toggle: {}",
        tag(&p, "ff")
    );
    assert!(
        !tag(&p, "lk").contains(" hidden"),
        "the view link works for any model"
    );
}

#[test]
fn lineage_model_keeps_the_lineage_controls() {
    let p = page(LINEAGE);
    assert!(p.contains("\"lineage\":true"));
    assert!(
        !tag(&p, "fdl").contains(" hidden"),
        "source filter: {}",
        tag(&p, "fdl")
    );
    assert!(
        !tag(&p, "ff").contains(" hidden"),
        "flow toggle: {}",
        tag(&p, "ff")
    );
}

/// A character that needs a colour-emoji font: without one (headless Chromium, many Linux machines, some phones) it
/// renders as an empty box.
const fn emoji(c: char) -> bool {
    matches!(c as u32,
        0x1F000..=0x1FAFF // pictographs, emoticons, transport, supplemental symbols
        | 0xFE0F // emoji presentation selector
        | 0x23E9..=0x23FA // ⏩ … ⏸ ⏱ ⏺
        | 0x25B6 | 0x25C0 // ▶ ◀
        | 0x2600 | 0x2601 // ☀ ☁
        | 0x26F6 // ⛶
        | 0x2795..=0x2797 // ➕ ➖ ➗
    )
}

#[test]
fn page_chrome_draws_its_icons_instead_of_emoji() {
    for p in [page(STRUCTURE), page(LINEAGE)] {
        // The model's own icon text stays in the data; everything else must not need an emoji font.
        let chrome = p.replace("\"icon\":\"🗄️\"", "");
        let found: Vec<(usize, char)> = chrome.char_indices().filter(|(_, c)| emoji(*c)).collect();
        assert!(
            found.is_empty(),
            "emoji in the page: {:?}",
            found
                .iter()
                .take(8)
                .map(|(i, c)| (
                    c,
                    chrome
                        .get(i.saturating_sub(40)..*i)
                        .unwrap_or_default()
                        .to_owned()
                ))
                .collect::<Vec<_>>()
        );
        assert!(
            p.contains("<svg class=\"ic\""),
            "the toolbar draws its icons"
        );
    }
}

#[test]
fn embed_mode_uses_the_compact_toolbar_at_any_width_and_opens_fitted() {
    let p = page(STRUCTURE);
    // `?embed=1` marks the root; the compact toolbar rules then apply without the width query.
    assert!(p.contains("embed=1"), "the page reads ?embed=1");
    assert!(p.contains("classList.add(\"embed\")"));
    for rule in [
        "html.embed #zm{display:inline-block}",
        "html.embed #z:not(.open)>:not(#zm):not(.grp:first-of-type){display:none}",
    ] {
        assert!(p.contains(rule), "{rule}");
    }
    assert!(
        p.contains("if(EMBED){document.documentElement.classList.add(\"embed\");zoom(fitAll())"),
        "an embedded page opens fitted"
    );
}

#[test]
fn fit_all_leaves_room_for_the_bottom_panel() {
    let p = page(STRUCTURE);
    // The sticky hint/detail panel covers the bottom of the window: the fitted height subtracts the part it covers.
    assert!(
        p.contains("panelCover=()=>"),
        "the page measures the bottom panel"
    );
    assert!(p.contains("-16-panelCover())/V.viewBox.baseVal.height"));
}

#[test]
fn ukrainian_mode_translates_the_panel_strings() {
    let p = page(STRUCTURE);
    // A heading with a count keeps the count in its own text node, so the plain key translates.
    assert!(
        p.contains("const h=el(\"b\",title);h.append(\" (\"+list.length+\")\")"),
        "link list heading"
    );
    assert!(p.contains("\"Receives from\":\"Отримує від\""));
    assert!(
        p.contains("\"role\":\"collection and storage\""),
        "the panel data is English too"
    );
    for (en, uk) in [
        ("result", "результат"),
        ("collection and storage", "збір і зберігання"),
        ("consumer", "споживач"),
    ] {
        assert!(p.contains(&format!("\"{en}\":\"{uk}\"")), "role {en}");
    }
    assert!(
        p.contains("el(\"span\",\"in:\"),\" \"+i.path.join(\" › \")"),
        "the path note keeps its label apart"
    );
    assert!(p.contains("\"in:\":\"у:\""));
}

#[test]
fn the_canvas_follows_the_app_theme_by_default() {
    let p = page(STRUCTURE);
    assert!(
        p.contains("let wm=\"auto\";try{wm=localStorage.getItem(KW)||\"auto\"}"),
        "a dark app gets a dark canvas unless the reader chose light"
    );
}

#[test]
fn a_structure_model_focuses_on_direct_neighbours_and_lists_a_hub_instead_of_lighting_it() {
    let p = page(STRUCTURE);
    // Lineage keeps the whole chain; a structure model lights the box and its direct neighbours, and only its own
    // lines, and none of them for a hub (more than HUB links): the panel lists the neighbours instead.
    assert!(p.contains(
        "function focusPin(id){if(LIN){mark(chain(id),true);return}const s=near(id);mark(s,false);"
    ));
    assert!(p.contains("if(s.size-1<=HUB)"));
    assert!(p.contains("else if(PIN)focusPin(PIN)"));
}

#[test]
fn panel_draws_a_known_node_icon() {
    let p = page(STRUCTURE);
    assert!(
        p.contains("\"glyph\":\"database\""),
        "the panel and tooltip get the drawn icon's name"
    );
}

/// Run `script` after the page's inline-markdown helper in node; `None` when node is not installed.
#[expect(clippy::print_stdout, reason = "says why a node test was skipped")]
fn node_eval(script: &str) -> Option<String> {
    let ok = Command::new("node")
        .arg("--version")
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        println!("skipped: node is not installed");
        return None;
    }
    let out = Command::new("node")
        .arg("-e")
        .arg(format!("{}\n{script}", html::INLINE_MD))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    Some(String::from_utf8(out.stdout).unwrap().trim().to_owned())
}

/// With the wasm engine folds live in `FOLD`, and a redraw (`render`) must label the button from it.
#[test]
fn a_redraw_keeps_the_fold_buttons_label() {
    let p = page(STRUCTURE);
    let start = p.find("function render(){").unwrap();
    let end = p.find("function toggle(id){").unwrap();
    let render = p.get(start..end).unwrap();
    let script = format!(
        r#"{render}
let WX={{}},FOLD=["g"],TV=false,GR=[],COV={{}};const CL=new Set(),fo={{}};
const V={{querySelectorAll:()=>[]}},$=()=>fo,hsync=()=>{{}};
render();const folded=fo.textContent;
FOLD=[];render();const open=fo.textContent;
WX=null;CL.add("g");render();
console.log([folded,open,fo.textContent].join("|"))"#
    );
    let Some(out) = node_eval(&script) else {
        return;
    };
    assert_eq!(out, "Expand all|Collapse all|Expand all");
}

/// The covers are made before the page's language script has run: the hint must follow the language at collapse.
#[test]
fn a_collapsed_cover_is_written_in_the_canvas_language() {
    let p = page(STRUCTURE);
    let start = p.find("let GR=[],COV={};").unwrap();
    let end = p.find(r#"$("fo").onclick="#).unwrap();
    let folding = p.get(start..end).unwrap();
    let script = format!(
        r#"{folding}
const mk=()=>({{style:{{}},attrs:{{}},kids:[],dataset:{{}},textContent:"",setAttribute(k,v){{this.attrs[k]=v}},
 getAttribute(k){{return this.attrs[k]}},append(...a){{this.kids.push(...a)}},addEventListener(){{}},querySelector(){{return null}}}});
globalThis.window=globalThis;globalThis.document={{createElementNS:mk}};
const NS="",WX=null,FOLD=[],TV=false,fo={{}},$=()=>fo,hsync=()=>{{}};
const g=mk();g.dataset.id="g";g.attrs["aria-label"]="G";
g.querySelector=s=>s==="rect"?mk():s===":scope > text"?{{textContent:"G · 2"}}:null;
const V={{querySelectorAll:s=>s==="g.group"?[g]:[],querySelector:()=>null,insertBefore(){{}}}};
bindFold();
globalThis.atlasLang={{get:()=>["uk","auto"]}};
CL.add("g");render();
const text=COV.g.kids.find(k=>k.kids.length).kids;
console.log(text[text.length-1].textContent)"#
    );
    let Some(out) = node_eval(&script) else {
        return;
    };
    assert_eq!(out, "2 рамки · розгорнути");
}

#[test]
fn inline_markdown_splits_code_and_bold_and_keeps_the_rest_as_text() {
    let Some(out) = node_eval(
        r#"console.log(JSON.stringify([
  mdTok("a `x<y` **b** c"),
  mdTok("`open only"),
  mdTok("<script>alert(1)</script> **`no nest`**"),
  mdTok("two `a` and `b`"),
  mdTok("")
]))"#,
    ) else {
        return;
    };
    assert_eq!(
        out,
        concat!(
            r#"[[["t","a "],["c","x<y"],["t"," "],["b","b"],["t"," c"]],"#,
            r#"[["t","`open only"]],"#,
            r#"[["t","<script>alert(1)</script> "],["b","`no nest`"]],"#,
            r#"[["t","two "],["c","a"],["t"," and "],["c","b"]],"#,
            r#"[]]"#
        )
    );
}

/// The part of the page script from `from` up to `to`.
fn between<'a>(page: &'a str, from: &str, to: &str) -> &'a str {
    let at = page.find(from).unwrap();
    let tail = page.get(at..).unwrap();
    tail.get(..tail.find(to).unwrap()).unwrap()
}

/// The panel's first child is the close button: a rename has to write the title, not that.
#[test]
fn a_rename_in_the_edit_panel_changes_the_title_and_keeps_the_close_button() {
    let p = page(STRUCTURE);
    let editor = between(&p, "function editor(k,i){", "let TA=null;");
    let script = format!(
        r#"{editor}
const el=()=>({{append(){{}}}}),fields={{}},field=(l,v,f)=>(fields[l]=f,{{}}),setEdit=()=>{{}},DIRTY=false,$=()=>0;
const close={{textContent:"✕"}};let title={{textContent:"Old",replaceWith(n){{title=n}}}};
const titled=(t,i)=>({{textContent:i.label,replaceWith(n){{title=n}}}});
const P={{firstChild:close,querySelector:()=>title}};
editor("g",{{kind:"Container",label:"Old"}});fields.Name("New");
console.log([close.textContent,title.textContent].join("|"))"#
    );
    let Some(out) = node_eval(&script) else {
        return;
    };
    assert_eq!(out, "✕|New");
}

/// A collapsed container leaves a `fold-` entry that is not in the YAML: no list may offer it.
#[test]
fn the_container_lists_offer_no_collapsed_entry() {
    let p = page(STRUCTURE);
    let structure = between(&p, "function structure(k,i){", "const FORMATS=");
    let fill = between(&p, "const fill=()=>{", "const sync=()=>");
    let script = format!(
        r#"{structure}
const made=[],el=tag=>{{const e={{tag,kids:[],append(...a){{this.kids.push(...a)}}}};made.push(e);return e}};
class Option{{constructor(text,value){{this.value=value}}}}
const I={{g:{{kind:"Container",label:"G"}},"fold-g":{{kind:"Container",label:"G · collapsed",_fold:"g"}},n:{{role:"x",label:"N"}}}};
const as=el(),ag=el(),$=id=>id==="as"?as:ag;
{fill}
structure("n",I.n);const move=made.find(e=>e.tag==="select");fill();
console.log([move,ag].map(s=>s.kids.map(o=>o.value).join(",")).join("|"))"#
    );
    let Some(out) = node_eval(&script) else {
        return;
    };
    assert_eq!(out, ",-,g|,g");
}

/// Both rules have the same specificity: the one that keeps a path lit has to come after the one that dims.
#[test]
fn path_mode_keeps_the_path_lit() {
    let p = page(STRUCTURE);
    let dim = p.find("svg.sq .group{opacity:.15}").unwrap();
    let lit = p.find("svg.sq .sqk{opacity:1}").unwrap();
    assert!(lit > dim);
}

#[test]
fn the_wasm_load_keeps_the_layout_button_of_a_one_layout_model_hidden() {
    let p = page(STRUCTURE);
    assert!(p.contains(r#"$("ob").hidden=!!(I._model&&I._model.oneLayout);"#));
    assert!(!p.contains(r#"$("ob").hidden=false"#));
}

/// Turning editing on redraws what the panel shows: an element, the model or a line.
#[test]
fn the_edit_button_redraws_the_open_panel() {
    let p = page(STRUCTURE);
    let click = between(&p, r#"$("fe").onclick="#, "function saved(){");
    let script = format!(
        r#"const fields={{}},$=k=>fields[k]||(fields[k]={{setAttribute(){{}}}}),V={{classList:{{toggle(){{}}}}}},I={{t:1,_model:1}};
const out=[],show=k=>out.push("show "+k),showEdge=e=>out.push("line "+e),P={{dataset:{{}}}};let ED=false,HID="t",EP=null;
{click}
P.dataset.k="_model";fields.fe.onclick();
delete P.dataset.k;EP="a-b";fields.fe.onclick();
EP=null;fields.fe.onclick();
console.log(out.join("|"))"#
    );
    let Some(out) = node_eval(&script) else {
        return;
    };
    assert_eq!(out, "show _model|line a-b");
}

#[test]
fn the_panel_lists_members_once() {
    let p = page(STRUCTURE);
    assert!(
        p.contains(r#"if(i.kind!=="Container"&&i.members&&i.members.length)P.append(el("pre""#)
    );
    assert!(p.contains(r#"if(i.kind==="Container"&&i.members&&i.members.length)P.append(row("#));
}

#[test]
fn the_keyboard_finds_a_trunk_by_any_of_its_targets() {
    let p = page(STRUCTURE);
    assert!(p.contains(r#"(x.dataset.to||"").split(" ").includes(id)"#));
}
