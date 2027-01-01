//! One self-contained HTML page (inline SVG, a small click panel, no external requests) and the print page for PDF.

use serde_json::json;

use crate::layout::Layout;
use crate::model::{Attachment, Model, Node, Part, UNKNOWN_COLOR, UNKNOWN_ID};
use crate::svg::esc;

/// Which document contents go into the page: the example texts and the parts' texts and pictures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Documents {
    /// Everything (the default).
    #[default]
    All,
    /// Only what is not marked `export: false`.
    Marked,
    /// No document content; labels, details and the part names stay.
    None,
}

impl Documents {
    fn allows(self, node_export: bool, part_export: bool) -> bool {
        match self {
            Self::All => true,
            Self::Marked => node_export && part_export,
            Self::None => false,
        }
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding, for the pictures in `data:` URIs.
#[must_use]
pub fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                let idx = usize::try_from((n >> (18 - 6 * i)) & 63).unwrap_or(0);
                out.push(char::from(B64[idx]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Attachments as panel data: a link keeps its url, an embedded file becomes a `data:` URI when the policy allows it.
fn attachments_json(list: &[Attachment], allowed: impl Fn(bool) -> bool) -> Vec<serde_json::Value> {
    list.iter()
        .map(|a| {
            let shown = allowed(a.export);
            let href = match (&a.url, &a.data) {
                (Some(u), _) => u.clone(),
                (None, Some((media, bytes))) if shown => {
                    format!("data:{media};base64,{}", base64(bytes))
                }
                _ => String::new(),
            };
            let size = a.data.as_ref().map_or(0, |(_, b)| b.len());
            json!({
                "name": a.name,
                "detail": a.detail,
                "text": if shown { a.text.as_str() } else { "" },
                "image": a.data.as_ref().is_some_and(|(m, _)| m.starts_with("image/")),
                "link": a.url.is_some(),
                "href": href,
                "size": size,
                "file": a.file,
                "withheld": a.url.is_none() && !shown,
            })
        })
        .collect()
}

fn part_json(node: &Node, part: &Part, docs: Documents) -> serde_json::Value {
    let shown = docs.allows(node.export, part.export);
    let images: Vec<String> = if shown {
        part.image_data
            .iter()
            .map(|(media, bytes)| format!("data:{media};base64,{}", base64(bytes)))
            .collect()
    } else {
        Vec::new()
    };
    json!({
        "name": part.name,
        "format": part.format.name(),
        "format_key": serde_json::to_value(part.format).unwrap_or_default(),
        "export": part.export,
        "tag": part.format.tag(),
        "detail": part.detail,
        "example": if shown { part.example.as_str() } else { "" },
        "images": images,
        "attachments": attachments_json(&part.attachments, |e| docs.allows(node.export, part.export && e)),
        "withheld": !shown && (!part.example.is_empty() || !part.image_data.is_empty()),
    })
}

/// A neighbour in the panel: the other end of a line, with the line's label and flag.
fn neighbour(model: &Model, other: &str, edge: &crate::model::Edge) -> serde_json::Value {
    let label = model
        .nodes
        .iter()
        .find(|n| n.id == other)
        .map(|n| n.label.as_str())
        .or_else(|| {
            model
                .divisions
                .iter()
                .find(|d| d.id == other)
                .map(|d| d.label.as_str())
        })
        .unwrap_or(other);
    json!({"id": other, "label": label, "line": edge.label, "covered": edge.covered, "style": edge.style, "width": edge.width, "key": format!("{}>{}", edge.from, edge.to)})
}

/// Lines into and out of a box, for the panel.
fn links(model: &Model, id: &str) -> (Vec<serde_json::Value>, Vec<serde_json::Value>) {
    let into = model
        .edges
        .iter()
        .filter(|e| e.to == id)
        .map(|e| neighbour(model, &e.from, e))
        .collect();
    let out = model
        .edges
        .iter()
        .filter(|e| e.from == id)
        .map(|e| neighbour(model, &e.to, e))
        .collect();
    (into, out)
}

/// The names of the containers a box sits in, outermost first.
fn group_path(model: &Model, group: Option<&String>) -> Vec<String> {
    let mut path = Vec::new();
    let mut cur = group;
    for _ in 0..=model.groups.len() {
        let Some(g) = cur.and_then(|id| model.groups.iter().find(|g| &g.id == id)) else {
            break;
        };
        path.push(g.label.clone());
        cur = g.parent.as_ref();
    }
    path.reverse();
    path
}

/// The built-in unknown source as the page's controls name it: English like the rest of the page source, Ukrainian
/// after the dictionary pass (the layout keeps the model's [`crate::model::UNKNOWN_LABEL`] for the picture).
const UNKNOWN_PAGE_LABEL: &str = "Source unknown";

const fn kind_name(k: crate::model::Kind) -> &'static str {
    match k {
        crate::model::Kind::Source => "Source",
        crate::model::Kind::Document => "Document",
        crate::model::Kind::Datum => "Data",
        crate::model::Kind::Program => "Program",
        crate::model::Kind::Operation => "Operation",
    }
}

const fn role_name(r: crate::model::Role) -> &'static str {
    match r {
        crate::model::Role::Collector => "collection and storage",
        crate::model::Role::Output => "result",
        crate::model::Role::Consumer => "consumer",
    }
}

/// JSON text for the click panel: id to label, kind, when, sources, detail, example, parts.
#[must_use]
pub fn info_json(model: &Model, layout: &Layout, docs: Documents) -> String {
    let mut map = serde_json::Map::new();
    for g in &layout.groups {
        if let Some(def) = model.groups.iter().find(|d| d.id == g.id) {
            let members: Vec<&str> = model
                .nodes
                .iter()
                .filter(|n| n.group.as_deref() == Some(def.id.as_str()))
                .map(|n| n.label.as_str())
                .collect();
            map.insert(
                g.id.clone(),
                json!({"kind": "Container", "label": def.label, "icon": def.icon, "detail": def.detail, "tags": def.tags, "path": group_path(model, def.parent.as_ref()), "members": members, "sources": []}),
            );
        }
    }
    for p in &layout.nodes {
        let value = if p.id == UNKNOWN_ID {
            json!({"kind": "Source", "label": UNKNOWN_PAGE_LABEL, "detail": "The source of this data is not known yet. It needs to be found out.", "sources": [], "out": model.nodes.iter().filter(|n| n.unknown).map(|n| json!({"id": n.id, "label": n.label, "line": "", "covered": true, "key": ""})).collect::<Vec<_>>()})
        } else if let Some(d) = model.divisions.iter().find(|d| d.id == p.id) {
            json!({"kind": "Source", "label": d.label, "icon": d.icon, "detail": d.detail, "tags": d.tags, "color": d.color, "path": group_path(model, d.group.as_ref()), "sources": [], "out": model.nodes.iter().filter(|n| n.sources.contains(&d.id)).map(|n| json!({"id": n.id, "label": n.label, "line": "", "covered": true, "key": ""})).collect::<Vec<_>>()})
        } else if let Some(n) = model.nodes.iter().find(|n| n.id == p.id) {
            let sources: Vec<serde_json::Value> = if n.unknown {
                vec![json!({"id": UNKNOWN_ID, "label": UNKNOWN_PAGE_LABEL, "color": UNKNOWN_COLOR})]
            } else {
                n.sources
                    .iter()
                    .filter_map(|s| {
                        model
                            .divisions
                            .iter()
                            .find(|d| &d.id == s)
                            .map(|d| json!({"id": d.id, "label": d.label, "color": d.color}))
                    })
                    .collect()
            };
            let (into, out) = links(model, &n.id);
            let example = if docs.allows(n.export, true) {
                n.example.as_str()
            } else {
                ""
            };
            let parts: Vec<_> = n.parts.iter().map(|p| part_json(n, p, docs)).collect();
            let path = group_path(model, n.group.as_ref());
            json!({"kind": kind_name(n.kind), "role": role_name(n.role), "tags": n.tags, "in": into, "out": out, "path": path, "export": n.export, "label": n.label, "icon": n.icon, "when": n.when, "detail": n.detail, "members": n.members, "example": example, "withheld": !n.example.is_empty() && example.is_empty(), "parts": parts, "sources": sources, "attachments": attachments_json(&n.attachments, |e| docs.allows(n.export, e))})
        } else {
            continue;
        };
        map.insert(p.id.clone(), value);
    }
    // A box icon the SVG draws gets the same drawing in the panel and the tooltip (no emoji font needed).
    for v in map.values_mut() {
        let glyph = v
            .get("icon")
            .and_then(serde_json::Value::as_str)
            .and_then(crate::svg::icon_name);
        if let (Some(g), Some(o)) = (glyph, v.as_object_mut()) {
            o.insert("glyph".to_owned(), g.into());
        }
    }
    map.insert(
        "_model".to_owned(),
        json!({"label": model.title, "lineage": model.uses_lineage(), "oneLayout": model.layers_only(),"lang": lang_code(model.lang), "kinds": serde_json::to_value(&model.kinds).unwrap_or_default(), "attachments": attachments_json(&model.attachments, |e| docs.allows(true, e)), "glossary": model.glossary.iter().map(|g| json!({"term": g.term, "full": g.full, "detail": g.detail})).collect::<Vec<_>>()}),
    );
    // "</" must not end the script block.
    serde_json::Value::Object(map)
        .to_string()
        .replace('<', "\\u003c")
}

/// Dictionary pass that switches the page controls between Ukrainian and English.
const I18N: &str = include_str!("i18n.js");

/// Inline markdown in a description: `code` and **bold**, nothing else. `mdTok` splits the text into
/// `[kind, text]` pairs (`t` text, `c` code, `b` bold; an unmatched marker stays text); `md` builds DOM nodes with
/// `textContent` only, so the text is never parsed as HTML.
pub const INLINE_MD: &str = r#"function mdTok(s){const o=[];let t="",i=0;const flush=()=>{if(t){o.push(["t",t]);t=""}};
 while(i<s.length){
  if(s[i]==="`"){const j=s.indexOf("`",i+1);if(j>i+1){flush();o.push(["c",s.slice(i+1,j)]);i=j+1;continue}}
  else if(s.startsWith("**",i)){const j=s.indexOf("**",i+2);if(j>i+2){flush();o.push(["b",s.slice(i+2,j)]);i=j+2;continue}}
  t+=s[i];i++}
 flush();return o}
function md(s){const f=document.createDocumentFragment();mdTok(s||"").forEach(([k,v])=>f.append(k==="t"?document.createTextNode(v):el(k==="c"?"code":"b",v)));return f}
"#;

/// Share link (view state in the URL hash), orientation switch, table view, copy-link button.
const SHARE: &str = include_str!("share.js");

const SCRIPT: &str = r##"
const V=document.querySelector("#d svg"),NS="http://www.w3.org/2000/svg";let W0=V.viewBox.baseVal.width,Z=1,PIN=null,ED=false,HID="",HT=0,HREADY=false,TV=false,ORI=typeof ORI0==="string"?ORI0:"columns";
const $=id=>document.getElementById(id);
function zoom(f){Z=Math.min(4,Math.max(0.1,f));V.style.width=(W0*Z)+"px";V.style.height="auto";hsync()}
/* zoom keeping the point under (cx,cy) in place */
function zoomAt(f,cx,cy){const D=$("d"),r=V.getBoundingClientRect(),ux=(cx-r.left)/Z,uy=(cy-r.top)/Z;zoom(f);const r2=V.getBoundingClientRect();D.scrollLeft+=r2.left+ux*Z-cx;D.scrollTop+=r2.top+uy*Z-cy;const r3=V.getBoundingClientRect();scrollBy(r3.left+ux*Z-cx,r3.top+uy*Z-cy)}
$("zi").onclick=()=>zoom(Z*1.25);$("zo").onclick=()=>zoom(Z/1.25);$("z1").onclick=()=>zoom(1);
/* the part of the window the sticky hint/detail panel covers: a fitted view must not end under it */
const panelCover=()=>{const p=$("p");if(!p||p.hidden)return 0;const r=p.getBoundingClientRect();return Math.max(0,Math.min(r.height,innerHeight-r.top))};
const fitW=()=>($("d").clientWidth-16)/W0,fitAll=()=>Math.min(fitW(),Math.max(40,innerHeight-$("d").getBoundingClientRect().top-16-panelCover())/V.viewBox.baseVal.height);
$("zf").onclick=()=>zoom(fitW());$("za").onclick=()=>{zoom(fitAll());$("d").scrollTo(0,0)};
{const pt=new Map();let d0=0,z0=1;const D=$("d");D.style.touchAction="pan-x pan-y";
 const dist=()=>{const[a,b]=[...pt.values()];return Math.hypot(a[0]-b[0],a[1]-b[1])};
 D.addEventListener("pointerdown",e=>{if(e.pointerType!=="touch")return;pt.set(e.pointerId,[e.clientX,e.clientY]);if(pt.size===2){d0=dist();z0=Z}});
 D.addEventListener("pointermove",e=>{if(!pt.has(e.pointerId))return;pt.set(e.pointerId,[e.clientX,e.clientY]);if(pt.size===2&&d0>0){const[a,b]=[...pt.values()];zoomAt(z0*dist()/d0,(a[0]+b[0])/2,(a[1]+b[1])/2)}});
 const up=e=>{pt.delete(e.pointerId);if(pt.size<2)d0=0};D.addEventListener("pointerup",up);D.addEventListener("pointercancel",up)}
{const q=$("p");q.addEventListener("click",e=>{if(innerWidth<=700&&e.target===q&&e.offsetY<24)q.classList.toggle("min")})}
$("d").addEventListener("wheel",e=>{if(e.ctrlKey||e.metaKey){e.preventDefault();zoomAt(Z*Math.exp(-Math.max(-120,Math.min(120,e.deltaY))*0.002),e.clientX,e.clientY)}},{passive:false});
/* double-click on the empty canvas: fit */
$("d").addEventListener("dblclick",e=>{if(e.target.closest&&e.target.closest("g.node,g.edge,g.trunk,g.group,text,.tg,.cover"))return;zoom(fitAll());$("d").scrollTo(0,0)});
addEventListener("keydown",e=>{if(e.ctrlKey||e.metaKey||e.altKey||/^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName)||e.target.isContentEditable||document.querySelector(".mdl:not([hidden])"))return;
 const k=e.key;if(k==="+"||k==="="){zoom(Z*1.25)}else if(k==="-"){zoom(Z/1.25)}else if(k==="0"){zoom(1)}else if(k==="w"){zoom(fitW())}else if(k==="f"){zoom(fitAll())}else return;e.preventDefault()});
const EMBED=/[?&]embed=1(&|$)/.test(location.search);
if(EMBED){document.documentElement.classList.add("embed");zoom(fitAll());$("d").scrollTo(0,0)}else if(innerWidth<=700)zoom(fitW());
addEventListener("keydown",e=>{const g=e.target&&e.target.closest&&e.target.closest("g.node");if(!g||e.ctrlKey||e.metaKey||e.altKey||e.shiftKey)return;
 const dir={ArrowRight:[1,0],ArrowLeft:[-1,0],ArrowDown:[0,1],ArrowUp:[0,-1]}[e.key];if(!dir)return;
 const C=n=>{const r=n.getBoundingClientRect();return[r.left+r.width/2,r.top+r.height/2,r.width]},me=C(g),id=g.dataset.id;
 const vis=n=>{const r=n.getBoundingClientRect();return r.width>0&&n!==g};
 let pool;if(dir[0]){const ids=new Set((dir[0]>0?OUT:INN)[id]||[]);pool=[...V.querySelectorAll("g.node")].filter(n=>ids.has(n.dataset.id)&&vis(n))}
 else pool=[...V.querySelectorAll("g.node")].filter(n=>vis(n)&&Math.abs(C(n)[0]-me[0])<me[2]/2&&(C(n)[1]-me[1])*dir[1]>0);
 if(!pool.length&&dir[0])pool=[...V.querySelectorAll("g.node")].filter(n=>vis(n)&&(C(n)[0]-me[0])*dir[0]>me[2]/2);
 if(!pool.length)return;pool.sort((a,b)=>{const ca=C(a),cb=C(b);return Math.hypot(ca[0]-me[0],ca[1]-me[1])-Math.hypot(cb[0]-me[0],cb[1]-me[1])});
 e.preventDefault();pool[0].focus()});
const P=$("p"),T=$("t");let EP=null;
function el(tag,text,cls){const e=document.createElement(tag);if(text!==undefined)e.textContent=text;if(cls)e.className=cls;return e}
/* drawn icons (ICO: name to SVG body, from the crate's icons table): no emoji font needed */
function ic(n){const s=document.createElementNS(NS,"svg");[["class","ic"],["viewBox","0 0 16 16"],["aria-hidden","true"],["fill","none"],["stroke","currentColor"],["stroke-width","1.4"],["stroke-linecap","round"],["stroke-linejoin","round"]].forEach(([a,v])=>s.setAttribute(a,v));s.innerHTML=ICO[n]||"";return s}
function lbl(b,names,text){b.textContent="";[].concat(names).forEach(n=>b.append(ic(n)," "));b.append(text)}
function iel(tag,n,text,cls){const e=el(tag,text,cls);e.prepend(ic(n)," ");return e}
function titled(tag,i,cls){const e=el(tag,i.label,cls);if(i.glyph)e.prepend(ic(i.glyph)," ");else if(i.icon)e.prepend(i.icon+" ");return e}
/* lineage-only parts (source filter, kind and role chips, the flow animation) show only for a lineage model */
const LIN=!I._model||I._model.lineage!==false;
function kb(n){return n>1048576?(n/1048576).toFixed(1)+" MB":Math.max(1,Math.round(n/1024))+" KB"}
function atts(list,title){if(!list||!list.length)return null;const box=el("div",undefined,"atts");box.append(el("b",title||"Attachments"));
 list.forEach(a=>{const row=el("div",undefined,"att");
  if(a.href){const l=el("a",a.name);l.prepend(ic(a.link?"link":"clip")," ");l.href=a.href;
   if(a.link){l.target="_blank";l.rel="noopener noreferrer"}else l.download=a.file||a.name;row.append(l)}
  else{const s=el("span",a.name);s.prepend(ic(a.text&&!a.file?"note":"clip")," ");row.append(s)}
  if(a.size)row.append(el("span"," ("+kb(a.size)+")","note"));
  if(a.withheld)row.append(el("span"," — not in the export","note"));
  if(a.detail)row.append(el("div",a.detail,"detail"));
  if(a.image&&a.href){const im=el("img",undefined,"aimg");im.setAttribute("src",a.href);im.alt=a.name;im.loading="lazy";row.append(im)}
  if(a.text){const t=a.text,long=t.length>400||t.split("\n").length>8,p=el("div",t,"atext"+(long?" long":""));row.append(p);
   if(long){const b=el("button","Show all","lnk");b.type="button";b.onclick=()=>{const o=p.classList.toggle("long");b.textContent=o?"Show all":"Collapse"};row.append(b)}}
  box.append(row)});return box}
function chip(text,cls,color){const c=el("span",text,"chip"+(cls?" "+cls:""));if(color)c.style.borderColor=color;return c}
function go(id){if(I[id]){show(id);if(V.querySelector("g.node[data-id='"+id+"']")&&PIN!==id)pin(id)}}
const GLS=((I._model||{}).glossary||[]).map(e=>({...e,re:new RegExp("(?<![\\p{L}\\p{N}])"+e.term.replace(/[.*+?^${}()|[\]\\]/g,"\\$&")+"(?![\\p{L}\\p{N}])","u")}));
function glos(text){return GLS.filter(e=>e.re.test(text))}
function row(label,items){const r=el("div",undefined,"row");r.append(el("span",label,"rl"));items.forEach(x=>r.append(x));return r}
function linkList(title,list,editable){if(!list||!list.length)return null;const b=el("div",undefined,"links");const h=el("b",title);h.append(" ("+list.length+")");b.append(h);
 list.forEach(n=>{const r=el("div",undefined,"lk");const a=el("button",n.label,"lnk");a.type="button";a.onclick=()=>go(n.id);r.append(a);
  if(editable&&n.key){const t=el("input");t.type="text";t.value=(EDITS.edges&&EDITS.edges[n.key]&&EDITS.edges[n.key].label!==undefined)?EDITS.edges[n.key].label:n.line;t.placeholder="line label";t.setAttribute("aria-label","Line label to "+n.label);
   t.oninput=()=>setEdit("edges",n.key,"label",t.value);r.append(t);
   const ee=(EDITS.edges&&EDITS.edges[n.key])||{},cs=ee.style!==undefined?ee.style:(n.style||""),cw=ee.width!==undefined?ee.width:(n.width||0);
   const ss=el("select");ss.setAttribute("aria-label","Line style to "+n.label);[["","normal"],["solid","solid"],["dashed","dashed"],["dotted","dotted"]].forEach(([v,l])=>{const o=el("option",l);o.value=v;ss.append(o)});ss.value=cs;ss.onchange=()=>setEdit("edges",n.key,"style",ss.value);r.append(ss);
   const ws=el("select");ws.setAttribute("aria-label","Line width to "+n.label);[0,1,2,3,4,5,6,8].forEach(v=>{const o=el("option",v?String(v):"width");o.value=String(v);ws.append(o)});ws.value=String(cw);ws.onchange=()=>setEdit("edges",n.key,"width",Number(ws.value));r.append(ws);
   if(SERVER){const x=el("button","✕ line","lnk danger");x.type="button";x.title="Delete this line from the YAML";const [f,t]=n.key.split(">");x.onclick=async()=>{if(await ask("Delete the line from the YAML?","Delete"))patch({op:"disconnect",from:f,to:t})};r.append(x)}}
  else{if(n.line)r.append(el("span"," · "+n.line,"note"))}
  b.append(r)});return b}
// Modal dialog (replaces prompt/confirm/alert): fields [{id,label,value,type,multi,options,hint,required,pattern,title}] -> Promise of {id:value} or null.
function dlg(o){return new Promise(res=>{
 const back=el("div",undefined,"mdl");back.setAttribute("role","dialog");back.setAttribute("aria-modal","true");back.setAttribute("aria-label",o.title);
 const f=el("form",undefined,"yb");f.append(el("b",o.title));
 if(o.text)o.text.split("\n").forEach(t=>f.append(el("p",t,"mt")));
 const ins={};
 (o.fields||[]).forEach(d=>{const l=el("label");l.append(el("span",d.label));let c;
  if(d.options){c=el("select");d.options.forEach(x=>c.append(new Option(x[1],x[0])))}
  else if(d.multi){c=el("textarea");c.rows=3}
  else{c=el("input");c.type=d.check?"checkbox":d.type||"text";if(d.list){const dl=el("datalist");dl.id="dl-"+d.id;d.list.forEach(x=>dl.append(new Option(x)));l.append(dl);c.setAttribute("list",dl.id)}}
  if(d.check){c.checked=!!d.value;l.className="chk";l.prepend(c);l.append(" ",d.label);l.querySelector("span").remove()}else c.value=d.value||"";if(d.required)c.required=true;if(d.pattern)c.pattern=d.pattern;if(d.title)c.title=d.title;
  ins[d.id]=c;if(!d.check)l.append(c);if(d.hint)l.append(el("small",d.hint,"note"));f.append(l)});
 const err=el("pre");err.setAttribute("role","alert");err.hidden=true;f.append(err);
 const bar=el("div");const ok=el("button",o.ok||"OK","go");ok.type="submit";if(o.danger)ok.className="danger";
 const no=el("button","Cancel");no.type="button";bar.append(ok," ",no);f.append(bar);
 const prev=document.activeElement;
 const done=v=>{back.remove();if(prev&&prev.focus)prev.focus();res(v)};
 f.onsubmit=async e=>{e.preventDefault();const v={};Object.keys(ins).forEach(k=>{v[k]=ins[k].type==="checkbox"?ins[k].checked:ins[k].value});
  if(o.submit){ok.disabled=true;const m=await o.submit(v);ok.disabled=false;if(m){err.textContent=m;err.hidden=false;return}}done(v)};
 no.onclick=()=>done(null);back.onkeydown=e=>{if(e.key==="Escape"){e.stopPropagation();done(null)}};
 back.onmousedown=e=>{if(e.target===back)done(null)};
 back.append(f);document.body.append(back);
 const first=Object.values(ins)[0];(first||(o.danger?no:ok)).focus();if(first&&first.select)first.select()})}
const ask=(text,ok)=>dlg({title:"Confirm",text,ok,danger:true}).then(v=>!!v);
const note=text=>{dlg({title:"Attention",text})};
function field(label,value,onin,multi,type){const l=el("label",undefined,"fld");l.append(el("span",label));const f=el(multi?"textarea":"input");if(!multi)f.type=type||"text";else f.rows=3;f.value=value||"";f.oninput=()=>onin(f.value);l.append(f);return l}
function b64(url){return url.slice(url.indexOf(",")+1)}
function editor(k,i){const bucket=i.kind==="Container"?"groups":i.kind==="Source"?"divisions":"nodes";if(k==="unknown")return null;
 const box=el("div",undefined,"edit");box.append(el("b","✎ Editing (saved to the edits file)"));
 const set=(f,v)=>{setEdit(bucket,k,f,v);i[f]=v};
 box.append(field("Name",i.label,v=>{set("label",v);P.querySelector(".ptitle").replaceWith(titled("b",i,"ptitle"))}),field("Icon",i.icon||"",v=>set("icon",v)));
 if(bucket==="nodes")box.append(field("When",i.when||"",v=>set("when",v)));
 if(bucket==="divisions")box.append(field("Color",i.color||"#000000",v=>set("color",v),false,"color"));
 box.append(field("Description",i.detail||"",v=>set("detail",v),true));
 if(bucket==="nodes"){box.append(field("Example",i.example||"",v=>set("example",v),true));
  const l=el("label",undefined,"fld");const c=el("input");c.type="checkbox";c.checked=i.export!==false;c.onchange=()=>set("export",c.checked);l.append(c," in the export (--documents marked)");box.append(l)}
 if(bucket==="nodes"){const at=el("div",undefined,"fld");at.append(el("span","Attachments"));
  const f=el("input");f.type="file";f.multiple=true;f.setAttribute("aria-label","Add a file");
  f.onchange=()=>[...f.files].forEach(file=>attachFile(bucket,k,i,file,TA?TA.value:""));
  const n=el("input");n.type="text";n.placeholder="link name";n.setAttribute("aria-label","Link name");const u=el("input");u.type="url";u.placeholder="https://…";u.setAttribute("aria-label","Link URL");
  const ab=el("button","Add a link");ab.type="button";ab.onclick=()=>{if(!n.value||!/^https?:\/\//.test(u.value)){note("A name and an http(s) address are required");return}
   addAtt(bucket,k,{name:n.value,url:u.value,detail:""});(i.attachments=i.attachments||[]).push({name:n.value,href:u.value,link:true});show(k)};
  const ta=el("textarea");ta.rows=4;ta.placeholder="long text (alone, or a caption for a file or an image)";ta.setAttribute("aria-label","Long attachment text");
  const tb=el("button","Add text");tb.type="button";tb.onclick=()=>{if(!n.value||!ta.value.trim()){note("A name and a text are required");return}
   addAtt(bucket,k,{name:n.value,text:ta.value,detail:""});(i.attachments=i.attachments||[]).push({name:n.value,text:ta.value});ta.value="";show(k)};
  at.append(f,n,u,ab,ta,tb);box.append(at);at.dataset.ta="1";TA=ta}
 const sv=el("button","Save","edsave go");sv.type="button";sv.disabled=!DIRTY;sv.title="Save all edits to the file";sv.onclick=()=>$("fs").click();box.append(sv);
 return box}
let TA=null;
function attachFile(bucket,k,i,file,text){text=text||"";if(file.size>4194304){note(file.name+": more than 4 MB, add a link instead");return}
 const r=new FileReader();r.onload=()=>{const d=String(r.result);addAtt(bucket,k,{name:file.name,media:file.type,data:b64(d),detail:"",text});
  (i.attachments=i.attachments||[]).push({name:file.name,href:d,size:file.size,file:file.name,text,image:file.type.startsWith("image/")});show(k)};r.readAsDataURL(file)}
function addAtt(bucket,id,a){const e=((EDITS[bucket]=EDITS[bucket]||{})[id]=EDITS[bucket][id]||{});(e.add_attachments=e.add_attachments||[]).push(a);dirty()}
function dropAtt(bucket,id,name){const e=((EDITS[bucket]=EDITS[bucket]||{})[id]=EDITS[bucket][id]||{});
 const added=(e.add_attachments||[]).findIndex(a=>a.name===name);if(added>=0)e.add_attachments.splice(added,1);else(e.drop_attachments=e.drop_attachments||[]).push(name);dirty()}
function setEdit(bucket,id,f,v){((EDITS[bucket]=EDITS[bucket]||{})[id]=EDITS[bucket][id]||{})[f]=v;dirty()}
let DIRTY=false;
const KEY="atlas-diagram:"+SRC,OLDKEY="hqd:"+SRC;/* OLDKEY: edits saved by older pages */
function count(){let n=0;["nodes","divisions","groups","edges"].forEach(b=>{n+=Object.keys(EDITS[b]||{}).length});return n}
function marks(){V.querySelectorAll("g.edited").forEach(g=>g.classList.remove("edited"));
 ["nodes","divisions","groups"].forEach(b=>Object.keys(EDITS[b]||{}).forEach(id=>{const g=V.querySelector("g[data-id='"+id+"']");if(g)g.classList.add("edited")}))}
function dirty(){DIRTY=true;$("fs").disabled=false;$("fu").disabled=false;document.querySelectorAll(".edsave").forEach(b=>{b.disabled=false});
 const n=count();$("fm").textContent=n+" changes not saved to the file";marks();
 try{localStorage.setItem(KEY,JSON.stringify(EDITS))}catch(e){}}
function restore(){let t=null;try{t=localStorage.getItem(KEY)||localStorage.getItem(OLDKEY)}catch(e){}if(!t)return;let o;try{o=JSON.parse(t)}catch(e){return}
 Object.keys(o).forEach(b=>{if(b!=="title")EDITS[b]=o[b]});
 ["nodes","divisions","groups"].forEach(b=>Object.keys(EDITS[b]||{}).forEach(id=>{const e=EDITS[b][id];if(!I[id])return;
  ["label","icon","when","detail","example","color","export"].forEach(f=>{if(e[f]!==undefined)I[id][f]=e[f]});
  (e.add_attachments||[]).forEach(a=>{(I[id].attachments=I[id].attachments||[]).push(a.url?{name:a.name,href:a.url,link:true,text:a.text}:a.data?{name:a.name,href:"data:"+(a.media||"application/octet-stream")+";base64,"+a.data,file:a.name,text:a.text,image:(a.media||"").startsWith("image/")}:{name:a.name,text:a.text})})}));
 DIRTY=true;$("fs").disabled=false;$("fu").disabled=false;$("fm").textContent=count()+" changes restored from the browser, not in the file yet";marks()}
const P0=P.innerHTML;
function closePanel(){P.classList.remove("min");P.innerHTML=P0;delete P.dataset.k;PIN=null;if(EP){EP.classList.remove("epin");EP=null}V.querySelectorAll("g.node").forEach(n=>n.classList.remove("pin"));unfocus();HID="";hwrite()}
document.addEventListener("keydown",e=>{if(e.key==="Escape"&&!P.contains(document.activeElement)&&!document.querySelector("dialog[open]")&&(!$("a")||$("a").hidden)&&HID)closePanel()});
function show(k){const i=I[k];if(!i)return;P.classList.remove("min");P.textContent="";P.dataset.k=k;
 {const x=el("button","✕","pclose");x.type="button";x.title="Close (Esc)";x.setAttribute("aria-label","Close");x.onclick=closePanel;P.append(x)}
 if(i._fold&&WX){const u=el("button","⤢ Expand","lnk");u.type="button";u.onclick=()=>{closePanel();toggle(i._fold)};P.append(u)}
 P.append(titled("b",i,"ptitle"));
 if(SERVER&&!ED&&k!=="unknown"&&!i._fold){const eb=el("button","✎ Edit","lnk pedit");eb.type="button";eb.title="Turn editing on and change this element";eb.onclick=()=>{$("fe").click()};P.append(eb)}
 const meta=el("div",undefined,"meta");if(i.kind&&(LIN||!i.role))meta.append(chip(i.kind));if(i.role&&LIN)meta.append(chip(i.role));
 (i.tags||[]).forEach(t=>meta.append(chip("#"+t,"tagc")));if(i.when){const c=chip(" "+i.when,"when");c.prepend(ic("clock"));meta.append(c)}
 if(i.path&&i.path.length){const pn=el("span",undefined,"note");pn.append(el("span","in:")," "+i.path.join(" › "));meta.append(pn)}P.append(meta);
 if(i.sources&&i.sources.length){const r=el("div",undefined,"row");r.append(el("span","Sources","rl"));
  i.sources.forEach(s=>{const b=el("button","● "+s.label,"chip src");b.type="button";b.style.color=s.color;b.onclick=()=>go(s.id);r.append(b)});P.append(r)}
 if(i.detail){const d=el("p",undefined,"detail");d.append(md(i.detail));P.append(d)}
 if(i.kind!=="Container"&&i.members&&i.members.length)P.append(el("pre",i.members.join("\n"),"detail"));
 {const g=glos([i.label,i.detail,...(i.parts||[]).map(p=>p.name+" "+(p.detail||""))].join("\n"));if(g.length&&k!=="_model")P.append(row("Abbreviations",g.map(e=>el("span",e.term+" — "+e.full+(e.detail?". "+e.detail:""),"gl"))))}
 if(k==="_model"&&ED&&SERVER)P.append(kindsPanel());
 if(k==="_model"){const L=(I._model.glossary||[]);const em=ED&&SERVER;if(L.length||em){const d=el("div",undefined,"links");d.append(el("b","Glossary ("+L.length+")"));[...L].sort((a,b)=>a.term.localeCompare(b.term,"uk")).forEach(e=>{const r=el("div",undefined,"glr");r.append(el("b",e.term)," — "+e.full);if(e.detail)r.append(el("div",e.detail,"detail"));
   if(em){const eb=el("button","✎","lnk");eb.type="button";eb.title="Edit the term";eb.setAttribute("aria-label",eb.title);eb.onclick=()=>termForm(e);const db=el("button","✕","lnk danger");db.type="button";db.title="Delete the term from the YAML";db.setAttribute("aria-label",db.title);db.onclick=async()=>{if(await ask("Delete «"+e.term+"» from the glossary in the YAML?","Delete"))patch({op:"glossary_delete",term:e.term})};r.append(" ",eb," ",db)}
   d.append(r)});
   if(em){const ab=el("button","+ Term","lnk");ab.type="button";ab.onclick=()=>termForm();d.append(ab)}P.append(d)}}
 if(i.kind==="Container"&&i.members&&i.members.length)P.append(row("What is inside",[el("span",i.members.join(", "))]));
 [linkList("Receives from",i.in,ED),linkList(i.kind==="Source"?"Gives":"Passes to",i.out,ED&&i.kind!=="Source")].forEach(x=>{if(x)P.append(x)});
 if(i.example){P.append(el("pre",i.example))}
 else if(i.withheld)P.append(el("div","The example is not in the export.","note"));
 (i.parts||[]).forEach((p,pi)=>{const box=el("div",undefined,"part");
  box.append(el("span",p.tag,"tag"),el("b"," "+p.name+(p.tag==="…"||p.tag.startsWith("TXT")||p.tag==="IMG"?" · "+p.format:"")));
  if(p.detail){const d=el("div",undefined,"detail");d.append(md(p.detail));box.append(d)}
  if(p.example)box.append(el("pre",p.example));
  p.images.forEach(u=>{const im=el("img");im.setAttribute("src",u);im.alt=p.name;box.append(im)});
  const pa=atts(p.attachments);if(pa)box.append(pa);
  if(p.withheld)box.append(el("div","The content is not in the export.","note"));
  if(ED&&SERVER&&k[0]!=="_"){const eb=el("button","✎ Edit the part","lnk");eb.type="button";eb.onclick=()=>partForm(k,pi,p);
   const db=el("button","✕ Delete the part","lnk danger");db.type="button";db.onclick=async()=>{if(await ask("Delete the part «"+p.name+"» from the YAML?","Delete"))patch({op:"part_delete",id:k,index:pi})};box.append(eb," ",db)}
  P.append(box)});
 if(ED&&SERVER&&i.role&&k[0]!=="_"){const ap=el("button","+ Document part","lnk");ap.type="button";ap.onclick=()=>partForm(k);P.append(ap)}
 const na=atts(i.attachments);if(na){if(ED&&k!=="_model"){const bucket=i.kind==="Container"?"groups":i.kind==="Source"?"divisions":"nodes";
   na.querySelectorAll(".att").forEach((row,n)=>{const a=i.attachments[n];if(!a)return;const x=el("button","✕ remove","lnk");x.type="button";x.onclick=()=>{dropAtt(bucket,k,a.name);i.attachments.splice(n,1);show(k)};row.append(" ",x)})}
  P.append(na)}
 if(ED&&k!=="_model"){const ed=editor(k,i);if(ed)P.append(ed);if(SERVER&&k[0]!=="_")P.append(structure(k,i))}
 if(k!=="_model"){HID=k;hwrite()}}
const EDITS=JSON.parse(JSON.stringify(EX||{}));
$("fs").disabled=true;$("fu").disabled=true;restore();
$("fu").onclick=async()=>{if(!await ask("Discard all edits that are not in the file yet?","Discard edits"))return;try{localStorage.removeItem(KEY);localStorage.removeItem(OLDKEY)}catch(e){}DIRTY=false;location.reload()};
$("fe").onclick=()=>{ED=!ED;V.classList.toggle("ed",ED);$("fe").setAttribute("aria-pressed",ED);$("fe").textContent=ED?"✎ Editing on":"✎ Edit";
 $("fm").textContent=ED?"Click a box to change its text, attachments and lines":"";const cur=P.dataset.k;if(cur&&I[cur])show(cur);else if(EP)showEdge(EP)};
function saved(){DIRTY=false;document.querySelectorAll(".edsave").forEach(b=>{b.disabled=true});try{localStorage.removeItem(KEY);localStorage.removeItem(OLDKEY)}catch(e){}$("fu").disabled=true}
async function call(method,path,body){const r=await fetch(path+"?t="+encodeURIComponent(SERVER),{method,body});return{ok:r.ok,text:await r.text()}}
$("fs").onclick=async()=>{const json=JSON.stringify(EDITS,null,1);
 if(SERVER){$("fm").textContent="Saving…";try{const r=await call("PUT","/edits",json);
   if(!r.ok){$("fm").textContent="Not saved: "+r.text;return}saved();location.reload()}catch(e){$("fm").textContent="The server does not respond: "+e}return}
 const b=new Blob([json],{type:"application/json"}),a=document.createElement("a");a.href=URL.createObjectURL(b);a.download=SRC;a.click();
 saved();$("fm").textContent="Saved to «"+SRC+"»: put the file next to the model and regenerate the diagram"};
{const NAMES={auto:["half","Auto"],light:["sun","Light"],dark:["moon","Dark"]},ORIG=new WeakMap(),KEYT="atlas-diagram-theme";
 const apply=m=>{document.documentElement.dataset.theme=m;document.documentElement.style.colorScheme=m==="auto"?"":m;lbl($("th"),...NAMES[m]);
  for(const sh of document.styleSheets){let rs;try{rs=sh.cssRules}catch(e){continue}
   for(const r of rs){if(r.type!==CSSRule.MEDIA_RULE)continue;if(!ORIG.has(r))ORIG.set(r,r.media.mediaText);const o=ORIG.get(r);if(!/prefers-color-scheme/.test(o))continue;
    r.media.mediaText=m==="auto"?o:m==="dark"?"all":"not all"}}};
 let cur="auto";try{cur=localStorage.getItem(KEYT)||"auto"}catch(e){}if(!NAMES[cur])cur="auto";apply(cur);
 $("th").onclick=()=>{cur=cur==="auto"?"light":cur==="light"?"dark":"auto";apply(cur);try{localStorage.setItem(KEYT,cur)}catch(e){}}
 window.appTheme={get:()=>cur,set:m=>{if(NAMES[m]){cur=m;apply(m);try{localStorage.setItem(KEYT,cur)}catch(e){}}}}}

{const OC=new WeakMap(),A=["fill","stroke"];
 const dk=c=>{const m=/^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(c);if(!m)return c;let x=m[1];if(x.length===3)x=x.replace(/./g,"$&$&");
  const r=parseInt(x.slice(0,2),16)/255,g=parseInt(x.slice(2,4),16)/255,b=parseInt(x.slice(4),16)/255,mx=Math.max(r,g,b),mn=Math.min(r,g,b),l=(mx+mn)/2,d=mx-mn;
  let h=0,s=0;if(d){s=d/(1-Math.abs(2*l-1));h=mx===r?((g-b)/d+6)%6:mx===g?(b-r)/d+2:(r-g)/d+4;h*=60}
  let L,S=s;if(l>=.8){L=.09+(1-l)*.9;S=s*.55;if(l>.99){h=222;S=.15;L=.09}}else if(s<.2){L=Math.max(.58,Math.min(.92,1-l+.05))}else{L=Math.min(.8,Math.max(l,.66))}
  const f=n=>{const k=(n+h/30)%12,a=S*Math.min(L,1-L),v=L-a*Math.max(-1,Math.min(k-3,9-k,1));return Math.round(v*255).toString(16).padStart(2,"0")};return"#"+f(0)+f(8)+f(4)};
 const appDark=()=>{const t=document.documentElement.dataset.theme;return t==="dark"||(t!=="light"&&matchMedia("(prefers-color-scheme:dark)").matches)};
 const WN={auto:[["canvas","half"],"Auto"],light:[["canvas","sun"],"Light"],dark:[["canvas","moon"],"Dark"]},KW="atlas-diagram-wtheme";let wm="auto";try{wm=localStorage.getItem(KW)||"auto"}catch(e){}if(!WN[wm])wm="auto";
 const dark=()=>wm==="dark"||(wm==="auto"&&appDark());
 let busy=false;
 window.recolor=()=>{busy=false;const on=dark();$("d").dataset.w=on?"dark":"light";lbl($("wth"),...WN[wm]);const s=document.querySelector("#d svg");if(!s)return;
  for(const e of s.querySelectorAll("*")){let o=OC.get(e);for(const a of A){const v=e.getAttribute(a);if(v===null)continue;
    if(!o){o={};OC.set(e,o)}
    if(!(a in o)){if(!/^#/.test(v))continue;o[a]=v}
    e.setAttribute(a,on?dk(o[a]):o[a])}}
  /* the flow dashes contrast with their line: dark on a light line, white on a dark one */
  s.querySelectorAll(".fx").forEach(f=>{const l=f.previousElementSibling,c=(l&&l.getAttribute("stroke"))||f.parentNode.getAttribute("stroke"),m=c&&/^#([0-9a-f]{6})$/i.exec(c);if(!m){f.style.stroke="";return}
   const v=parseInt(m[1],16),y=(.299*(v>>16)+.587*((v>>8)&255)+.114*(v&255))/255;f.style.stroke=y>.62?"#14161b":"#fff"})};
 window.uncolor=(src,cl)=>{const a=src.querySelectorAll("*"),b=cl.querySelectorAll("*");a.forEach((e,i)=>{const o=OC.get(e);if(o&&b[i])for(const k in o)b[i].setAttribute(k,o[k])})};
 const q=()=>{if(!busy){busy=true;queueMicrotask(window.recolor)}};
 new MutationObserver(q).observe(document.querySelector("#d"),{childList:true,subtree:true});
 matchMedia("(prefers-color-scheme:dark)").addEventListener("change",q);
 document.getElementById("th").addEventListener("click",q);
 $("wth").onclick=()=>{wm=wm==="auto"?"light":wm==="light"?"dark":"auto";try{localStorage.setItem(KW,wm)}catch(e){}q()};
 window.wTheme={get:()=>wm,set:m=>{if(WN[m]){wm=m;try{localStorage.setItem(KW,wm)}catch(e){}q()}}};q()}
if(!SERVER)["fe","fu","fs"].forEach(i=>{$(i).hidden=true});
if(SERVER){$("fs").textContent="Save edits";$("fy").hidden=false;$("fv").hidden=false;
 {let stale=false;$("fv").onclick=()=>location.reload();
  const poll=async()=>{if(document.hidden||stale||!window.VER)return;try{const r=await call("GET","/version");if(r.ok&&r.text!==window.VER){stale=true;$("fv").classList.add("stale");lbl($("fv"),"refresh","The YAML changed: reload");$("fv").title="The files on disk changed. Unsaved edits stay after the reload."}}catch(e){}};
  setInterval(poll,2500);document.addEventListener("visibilitychange",poll)}
 const Y=document.createElement("div");Y.id="y";Y.hidden=true;Y.setAttribute("role","dialog");Y.setAttribute("aria-label","Model YAML editor");
 Y.innerHTML='<div class="yb"><b>Model YAML</b> <span class="note">Saved only if the model reads and passes validation. Comments are kept.</span><textarea id="yt" spellcheck="false" aria-label="Model YAML"></textarea><pre id="ym" role="alert" hidden></pre><div><button type="button" id="ys">Validate and save</button> <button type="button" id="yc">Close</button></div></div>';
 document.body.append(Y);const yt=$("yt"),ym=$("ym");
 const close=()=>{Y.hidden=true;$("fy").focus()};
 $("fy").onclick=async()=>{Y.hidden=false;ym.hidden=true;yt.value="Loading…";const r=await call("GET","/model");yt.value=r.text;yt.focus()};
 $("yc").onclick=close;
 Y.addEventListener("keydown",e=>{if(e.key==="Escape")close();if((e.ctrlKey||e.metaKey)&&e.key==="s"){e.preventDefault();$("ys").click()}});
 $("ys").onclick=async()=>{ym.hidden=true;const r=await call("PUT","/model",yt.value);
  if(!r.ok){ym.hidden=false;ym.textContent=r.text;return}location.reload()}}
function structure(k,i){const box=el("div",undefined,"part");box.append(el("b","Structure (YAML)"));
 const isG=i.kind==="Container",isD=i.kind==="Source",isN=!!i.role;
 if(isN||isD||isG){const l=el("label");l.append("Move to a container: ");const s=el("select");
  s.append(new Option("choose…",""),new Option("— no container —","-"));
  Object.keys(I).filter(x=>I[x].kind==="Container"&&x!==k&&!I[x]._fold).forEach(x=>s.append(new Option(I[x].label,x)));
  s.onchange=()=>{if(s.value)patch({op:"move",id:k,group:s.value==="-"?null:s.value})};l.append(s);box.append(l)}
 if(isN||isD||isG){const rn=el("button","✎ Change the identifier","lnk");rn.type="button";
  rn.onclick=async()=>{const r=await dlg({title:"Change the identifier",text:"All references in the YAML (sources, group, parent, edges) and in the edits file will be updated.",ok:"Rename",fields:[{id:"to",label:"New identifier",value:k,required:true,pattern:"[A-Za-z0-9_]+",title:"Latin letters, digits, underscore",hint:"Latin letters, digits, _"}]});const to=r&&r.to;if(to&&to!==k){history.replaceState(null,"","#"+to);patch({op:"rename",id:k,to})}};box.append(rn)}
 if(isN||isD||isG){const d=el("button","Delete from the YAML","danger");d.type="button";
  d.onclick=async()=>{if(await ask("Delete «"+i.label+"» from the YAML?\nAll its lines go with it; nested boxes and sources move to the parent container, and boxes without a source become «unknown».","Delete"))patch({op:"delete",id:k})};box.append(d)}
 return box}
const FORMATS=[["word","Word"],["excel","Excel"],["google_doc","Google Docs"],["google_sheet","Google Sheets"],["google_slides","Google Slides"],["powerpoint","PowerPoint"],["pdf","PDF"],["text","Text"],["text_images","Text with images"],["image","Images"],["other","Other"]];
// Edit or add one document part of box `id` (p undefined: a new one); the YAML patch runs inside the dialog, a refusal shows in it.
function partForm(id,idx,p){const cur=p||{name:"",format_key:"other",detail:"",example:"",export:true};
 return dlg({title:p?"Document part":"New document part",ok:p?"Save":"Add",fields:[
  {id:"name",label:"Name",value:cur.name,required:true},
  {id:"format",label:"Format",value:cur.format_key,options:FORMATS},
  {id:"detail",label:"Description",value:cur.detail,multi:true},
  {id:"example",label:"Example",value:cur.example,multi:true},
  {id:"export",label:"in the export (--documents marked)",value:cur.export!==false,check:true}],
  submit:async v=>{let op;
   if(!p){const f={name:v.name,format:v.format};if(v.detail)f.detail=v.detail;if(v.example)f.example=v.example;if(!v.export)f.export=false;op={op:"part_add",id,fields:f}}
   else{const ops=[];const set=(key,value)=>ops.push({op:"part_set",id,index:idx,key,value});
    if(v.name!==cur.name)set("name",v.name);if(v.format!==cur.format_key)set("format",v.format);
    if(v.detail!==(cur.detail||""))set("detail",v.detail||null);if(v.example!==(cur.example||""))set("example",v.example||null);
    if(v.export!==(cur.export!==false))set("export",v.export?null:false);
    if(!ops.length)return null;op={op:"many",ops}}
   const r=await call("POST","/patch",JSON.stringify(op));if(r.ok){location.reload();return null}return r.text}})}
// Add or edit one glossary term; the YAML patch runs inside the dialog.
function termForm(e){const cur=e||{term:"",full:"",detail:""};
 return dlg({title:e?"Glossary term":"New term",ok:e?"Save":"Add",fields:[
  {id:"term",label:"Abbreviation (as in the names)",value:cur.term,required:true},
  {id:"full",label:"Meaning",value:cur.full,required:true},
  {id:"detail",label:"Explanation",value:cur.detail||"",multi:true}],
  submit:async v=>{const op=e?{op:"glossary_set",term:e.term,new_term:v.term.trim(),full:v.full.trim(),detail:v.detail}:{op:"glossary_add",term:v.term.trim(),full:v.full.trim(),detail:v.detail};
   if(e&&v.term.trim()===e.term&&v.full.trim()===e.full&&v.detail===(e.detail||""))return null;
   const r=await call("POST","/patch",JSON.stringify(op));if(r.ok){location.reload();return null}return r.text}})}
// ==== Kinds and language panel (edit mode, serve): kinds: shape/stereotype/line style/width and lang: as line patches ====
function kindsPanel(){const M=I._model||{};const KS=M.kinds||{};const d=el("div",undefined,"links kp");d.append(el("b","Kinds and language"));
 const sel=(label,opts,cur,onset)=>{const l=el("label");l.append(label+" ");const s=el("select");opts.forEach(([v,t])=>{const o=el("option",t);o.value=v;s.append(o)});s.value=cur;s.onchange=()=>onset(s.value);l.append(s);return l};
 const lang=sel("Language",[["uk","UK"],["en","EN"]],M.lang||"en",v=>patch({op:"lang_set",value:v==="en"?null:v}));lang.className="kprow";d.append(lang);
 const shapes=[["","default"],["rect","rect"],["rounded","rounded"],["component","component"],["artifact","artifact"],["database","database"],["note","note"],["actor","actor"]];
 const lines=[["","default"],["solid","solid"],["dashed","dashed"],["dotted","dotted"]];
 const widths=[["","default"],...[1,2,3,4,5,6,7,8].map(n=>[String(n),String(n)])];
 [["source","Source"],["document","Document"],["datum","Data"],["program","Program"],["operation","Operation"]].forEach(([k,name])=>{
  const cur=KS[k]||{};const set=(key,v)=>patch({op:"kind_set",kind:k,key,value:v===""||v===false?null:v});
  const r=el("div",undefined,"kprow");r.append(el("b",name+": "));
  r.append(sel("shape",shapes,cur.shape||"",v=>set("shape",v)),"  ");
  const c=el("label","  ","chk");const cb=el("input");cb.type="checkbox";cb.checked=!!cur.stereotype;cb.onchange=()=>set("stereotype",cb.checked);c.prepend(cb);c.append("stereotype");r.append(c,"  ");
  r.append(sel("line",lines,cur.line_style||"",v=>set("line_style",v)),"  ");
  r.append(sel("width",widths,cur.line_width?String(cur.line_width):"",v=>set("line_width",v===""?"":Number(v))));d.append(r)});
 return d}
// ==== end of the kinds and language panel ====
async function patch(op){$("fm").textContent="Changing the YAML…";
 try{const r=await call("POST","/patch",JSON.stringify(op));
  if(!r.ok){$("fm").textContent="Not changed: "+r.text;note("Not changed, the file is as it was:\n"+r.text);return false}
  location.reload();return true}catch(e){$("fm").textContent="The server does not respond: "+e;return false}}
if(SERVER){$("fad").hidden=false;$("fk").hidden=false;
 const A=document.createElement("div");A.id="a";A.className="mdl";A.hidden=true;A.setAttribute("role","dialog");A.setAttribute("aria-label","Add to the model");
 A.innerHTML='<form class="yb" id="af"><b>Add to the YAML</b><label>What to add <select id="at"><option value="nodes">Box (document, data, program, operation)</option><option value="source">Source</option><option value="groups">Container</option></select></label><label>Name <input id="al" required></label><label>Identifier <input id="ai" required pattern="[A-Za-z0-9_]+" title="Latin letters, digits, underscore"></label><label>Icon <input id="an" size="4"></label><div data-for="nodes"><label>Kind <select id="ak"><option value="document">Document</option><option value="datum">Data</option><option value="program">Program</option><option value="operation">Operation</option></select></label><label>Column <select id="ar"><option value="collector">Collection</option><option value="output">Result</option><option value="consumer">Consumer</option></select></label><label>Sources <select id="as" multiple size="4"></select></label><label class="chk"><input type="checkbox" id="au"> source unknown</label></div><div data-for="source"><label>Color <input type="color" id="ac" value="#0072B2"></label></div><label>Container <select id="ag"></select></label><label>Description <textarea id="ad" rows="3"></textarea></label><pre id="am" role="alert" hidden></pre><div><button type="submit">Add and validate</button> <button type="button" id="ax">Close</button></div></form>';
 document.body.append(A);
 const fill=()=>{const s=$("as");s.textContent="";const g=$("ag");g.textContent="";g.append(new Option("— no container —",""));
  Object.keys(I).forEach(x=>{if(x[0]==="_"||I[x]._fold)return;if(I[x].kind==="Source"&&I[x].color)s.append(new Option(I[x].label,x));if(I[x].kind==="Container")g.append(new Option(I[x].label,x))})};
 const sync=()=>{const t=$("at").value;A.querySelectorAll("[data-for]").forEach(d=>d.hidden=d.dataset.for!==t);$("ag").previousSibling.textContent=t==="groups"?"Nested in ":"Container "};
 const closeA=()=>{A.hidden=true;$("fad").focus()};
 $("fad").onclick=()=>{fill();$("am").hidden=true;$("ai").value="new_"+Date.now().toString(36);sync();A.hidden=false;$("al").focus()};
 $("at").onchange=sync;$("ax").onclick=closeA;A.addEventListener("keydown",e=>{if(e.key==="Escape")closeA()});
 $("af").onsubmit=async e=>{e.preventDefault();const t=$("at").value,f={id:$("ai").value,label:$("al").value};
  if($("an").value)f.icon=$("an").value;if($("ad").value)f.detail=$("ad").value;
  if(t==="nodes"){f.kind=$("ak").value;f.role=$("ar").value;const sel=[...$("as").selectedOptions].map(o=>o.value);
   if($("au").checked)f.unknown=true;else if(sel.length)f.sources=sel;if($("ag").value)f.group=$("ag").value}
  else if(t==="source"){f.kind="source";f.color=$("ac").value;if($("ag").value)f.group=$("ag").value}
  else if($("ag").value)f.parent=$("ag").value;
  const r=await call("POST","/patch",JSON.stringify({op:"add",section:t==="source"?"nodes":t,fields:f}));
  if(!r.ok){$("am").hidden=false;$("am").textContent="Not added, the file is as it was:\n"+r.text;return}
  location.hash=f.id;location.reload()};
 let CF=null;const nodeG=id=>V.querySelector("g.node[data-id='"+id+"']");
 const stop=()=>{if(CF){const g=nodeG(CF);if(g)g.classList.remove("pin")}CF=null};
 $("fk").onclick=()=>{const on=$("fk").getAttribute("aria-pressed")!=="true";$("fk").setAttribute("aria-pressed",on);stop();
  $("fm").textContent=on?"Click the start of a line, then its end (Esc to leave)":""};
 const hit=async e=>{if($("fk").getAttribute("aria-pressed")!=="true")return;if(e.type==="keydown"&&e.key!=="Enter"&&e.key!==" ")return;
  const g=e.target.closest&&e.target.closest("g.node");if(!g)return;e.stopPropagation();e.preventDefault();const id=g.dataset.id;
  if(!lineEnd(id)){$("fm").textContent="A line joins boxes only (document, data, program, operation), not sources or collapsed containers";return}
  if(!CF){CF=id;g.classList.add("pin");$("fm").textContent="Start: «"+I[id].label+"». Now click the end";return}
  if(CF===id){stop();$("fm").textContent="Cancelled";return}
  const from=CF;const r=await dlg({title:"New line",text:"«"+I[from].label+"» → «"+I[id].label+"»",ok:"Connect",fields:[{id:"label",label:"Line label",hint:"may be empty"}]});stop();if(!r)return;
  patch({op:"connect",from,to:id,label:r.label})};
 V.addEventListener("click",hit,true);V.addEventListener("keydown",hit,true);
 document.addEventListener("keydown",e=>{if(e.key==="Escape"&&$("fk").getAttribute("aria-pressed")==="true"){$("fk").click()}})}
addEventListener("beforeunload",e=>{if(DIRTY){e.preventDefault();e.returnValue=""}});
let E,TR,OUT,INN;
function link(a,b){(OUT[a]=OUT[a]||[]).push(b);(INN[b]=INN[b]||[]).push(a)}
function index(){E=[...V.querySelectorAll("g.edge")].map(e=>[e.dataset.from,e.dataset.to]);
TR=[...V.querySelectorAll("g.trunk")].map(t=>[t.dataset.source,t.dataset.to.split(" ")]);
OUT={};INN={};E.forEach(([a,b])=>link(a,b));TR.forEach(([a,bs])=>bs.forEach(b=>link(a,b)))}
function walk(id,adj){const s=new Set([id]),q=[id];while(q.length){const x=q.pop();(adj[x]||[]).forEach(y=>{if(!s.has(y)){s.add(y);q.push(y)}})}return s}
function near(id){const s=new Set([id]);(OUT[id]||[]).forEach(x=>s.add(x));(INN[id]||[]).forEach(x=>s.add(x));return s}
function chain(id){return new Set([...walk(id,OUT),...walk(id,INN)])}
function branches(t,s){t.querySelectorAll("[data-b]").forEach(x=>x.classList.toggle("boff",!x.dataset.b.split(" ").some(i=>s.has(i))))}
function mark(s,strict){V.classList.add("dim");
 V.querySelectorAll("g.node").forEach(n=>n.classList.toggle("hit",s.has(n.dataset.id)));
 V.querySelectorAll("g.edge").forEach(e=>e.classList.toggle("hit",strict?s.has(e.dataset.from)&&s.has(e.dataset.to):false));
 V.querySelectorAll("g.trunk").forEach(t=>{const on=s.has(t.dataset.source)&&t.dataset.to.split(" ").some(x=>s.has(x));t.classList.toggle("hit",on);branches(t,on?s:new Set())})}
function focusOn(id){focusPin(id)}
/* a pinned box: lineage lights its whole chain; a structure model (a database) lights the direct neighbours and only
   the box's own lines, none for a hub, whose neighbours the panel lists */
const HUB=12;
function focusPin(id){if(LIN){mark(chain(id),true);return}const s=near(id);mark(s,false);
 if(s.size-1<=HUB)V.querySelectorAll("g.edge").forEach(e=>e.classList.toggle("hit",e.dataset.from===id||e.dataset.to===id))}
function unfocus(){if(EP)markEdge(EP);else if(PIN)focusPin(PIN);else V.classList.remove("dim")}
function markEdge(e){mark(new Set([e.dataset.from,e.dataset.to]),false);V.querySelectorAll("g.edge").forEach(x=>x.classList.toggle("hit",x===e))}
function pin(id){if(EP){EP.classList.remove("epin");EP=null}PIN=PIN===id?null:id;V.querySelectorAll("g.node").forEach(n=>n.classList.toggle("pin",n.dataset.id===PIN));unfocus()}
function tip(id,x,y){const i=I[id];if(!i)return;T.textContent="";let cut=false;
 const h=el("div","","th");h.append(titled("b",i));T.append(h);
 const meta=el("div","","tm"),FN={W:"Word",X:"Excel",GDoc:"Google Docs",GSheet:"Google Sheets",GSlides:"Google Slides",PPT:"PowerPoint",PDF:"PDF",TXT:"Text","TXT+IMG":"Text + images",IMG:"Image"};
 if(i.when)meta.append(iel("span","clock",i.when));
 if(i.parts&&i.parts.length)meta.append(iel("span","page",[...new Set(i.parts.map(p=>p.tag))].map(t=>FN[t]||t).join(" · ")));
 const fl=(i.attachments||[]).concat(...(i.parts||[]).map(p=>p.attachments||[]));
 if(fl.length)meta.append(iel("span","clip",String(fl.length)));
 if(meta.childNodes.length)T.append(meta);
 if(i.detail){const ls=i.detail.split("\n"),shown=ls.slice(0,4).map(l=>{if(l.length>90){cut=true;return l.slice(0,87)+"…"}return l});const d=el("div",undefined,"td");d.append(md(shown.join("\n")));T.append(d);if(ls.length>4){cut=true;T.append(el("div","… more lines: "+(ls.length-4),"tc"))}}
 if(fl.length){const n=fl.slice(0,3).map(a=>"• "+a.name).join("\n");T.append(el("div",n,"ta"));if(fl.length>3){cut=true;T.append(el("div","… more files: "+(fl.length-3),"tc"))}}
 {const g=glos(i.label+"\n"+(i.detail||""));if(g.length)T.append(el("div",g.map(e=>e.term+" — "+e.full).join("\n"),"gl tg"))}
 T.append(el("div",cut?"Click — full text and path in the panel below":"Click — details and path in the panel below","tf"));
 T.hidden=false;T.style.left="0";T.style.top="0";const r=T.getBoundingClientRect();
 T.style.left=Math.min(x+14,innerWidth-r.width-8)+"px";T.style.top=Math.min(y+14,innerHeight-r.height-8)+"px"}
function bindNodes(){V.querySelectorAll("g.node,g.group").forEach(g=>{const id=g.dataset.id,node=g.classList.contains("node");
 g.addEventListener("click",()=>{if(P.dataset.k===id){closePanel();return}show(id);if(node)pin(id)});
 g.addEventListener("dblclick",()=>{if(WX&&id.startsWith("fold-"))toggle(id.slice(5).replace(/:src$/,""))});
 g.addEventListener("keydown",e=>{if(e.target===g&&(e.key==="Enter"||e.key===" ")){e.preventDefault();if(P.dataset.k===id){closePanel();return}show(id);if(node)pin(id)}});
 g.addEventListener("mouseenter",e=>{if(node)focusOn(id);tip(id,e.clientX,e.clientY)});
 g.addEventListener("mousemove",e=>tip(id,e.clientX,e.clientY));
 g.addEventListener("mouseleave",()=>{unfocus();T.hidden=true});
 g.addEventListener("focus",()=>{if(node)focusOn(id)});
 g.addEventListener("blur",unfocus)});}
/* drag and drop: a file onto a box attaches it; a box onto a container moves it (edit mode, serve) */
const bucketOf=i=>i.kind==="Container"?"groups":i.kind==="Source"?"divisions":"nodes";
const hasFiles=e=>e.dataTransfer&&[...(e.dataTransfer.types||[])].includes("Files");
let DROP=null;const dropMark=g=>{if(DROP&&DROP!==g)DROP.classList.remove("drop");DROP=g;if(g)g.classList.add("drop")};
const boxAt=(x,y,sel)=>{const e=document.elementsFromPoint(x,y).find(n=>n.closest&&n.closest(sel));return e?e.closest(sel):null};
document.addEventListener("dragover",e=>{if(!hasFiles(e))return;e.preventDefault();const g=ED?boxAt(e.clientX,e.clientY,"g.node"):null;e.dataTransfer.dropEffect=g&&I[g.dataset.id]&&g.dataset.id!=="unknown"&&bucketOf(I[g.dataset.id])==="nodes"?"copy":"none";dropMark(g)});
document.addEventListener("dragleave",e=>{if(!e.relatedTarget)dropMark(null)});
document.addEventListener("drop",e=>{if(!hasFiles(e))return;e.preventDefault();const g=ED?boxAt(e.clientX,e.clientY,"g.node"):null;dropMark(null);
 if(!ED){note("To add a file, turn on «✎ Edit» and drop it on a box.");return}
 const id=g&&g.dataset.id,i=id&&I[id];if(!i||id==="unknown"||bucketOf(i)!=="nodes"){note("Drop the file on a box.");return}
 [...e.dataTransfer.files].forEach(f=>attachFile("nodes",id,i,f))});
(()=>{let st=null,ghost=null,moved=false;
 V.addEventListener("pointerdown",e=>{if(!(ED&&SERVER)||e.button!==0)return;const g=e.target.closest&&e.target.closest("g.node");if(!g||g.dataset.id==="unknown"||g.dataset.id.startsWith("fold-"))return;st={id:g.dataset.id,x:e.clientX,y:e.clientY,sh:e.shiftKey};moved=false});
 document.addEventListener("pointermove",e=>{if(!st)return;if(!moved){if(Math.hypot(e.clientX-st.x,e.clientY-st.y)<8)return;moved=true;ghost=el("div",(I[st.id]||{}).label||st.id,"ghost");document.body.append(ghost);V.classList.add("moving")}
  ghost.style.left=e.clientX+12+"px";ghost.style.top=e.clientY+12+"px";const nd=boxAt(e.clientX,e.clientY,"g.node"),g=nd||(st.sh?null:boxAt(e.clientX,e.clientY,"g.group"));dropMark(g&&g.dataset.id!==st.id&&!g.dataset.id.startsWith("fold-")?g:null)});
 const end=async e=>{if(!st)return;const id=st.id,sh=st.sh,was=moved,target=DROP,px=e.clientX,py=e.clientY;st=null;moved=false;if(ghost){ghost.remove();ghost=null}V.classList.remove("moving");dropMark(null);
  if(was){const stop=ev=>{ev.stopPropagation();ev.preventDefault()};window.addEventListener("click",stop,{capture:true,once:true});setTimeout(()=>window.removeEventListener("click",stop,true),0);
   const nm=x=>(I[x]||{}).label||x;
   if(target&&target.matches("g.node")){const tid=target.dataset.id;
    if(sh){if(!lineEnd(id)||!lineEnd(tid)){note("A line joins boxes only, not sources or collapsed containers");return}if(await ask("Draw a line «"+nm(id)+"» → «"+nm(tid)+"»?","Connect"))patch({op:"connect",from:id,to:tid,label:""});return}
    const tg=boxAt(px,py,"g.group"),gid=tg?tg.dataset.id:null;
    const r1=await call("POST","/patch",JSON.stringify({op:"move",id,group:gid}));if(!r1.ok){note("Not changed:\n"+r1.text);return}
    const r2=await call("POST","/patch",JSON.stringify({op:"order",id,before:tid}));if(!r2.ok){note("Not changed:\n"+r2.text);return}
    location.reload();return}
   if(target&&await ask("Move «"+nm(id)+"» into «"+nm(target.dataset.id)+"»?","Move"))patch({op:"move",id,group:target.dataset.id});
   else if(!target&&!sh&&V.contains(document.elementFromPoint(px,py))){const nd=V.querySelector("g[data-id='"+id+"']");if(nd){const r=nd.getBoundingClientRect();
    const inside=document.elementsFromPoint(r.left+r.width/2,r.top+r.height/2).some(n=>n.closest&&n.closest("g.group"));
    if(inside&&await ask("Take «"+nm(id)+"» out of its container to the top level?","Take out"))patch({op:"move",id,group:null})}}}};
 document.addEventListener("pointerup",end);document.addEventListener("pointercancel",()=>{if(st){st=null;moved=false;if(ghost){ghost.remove();ghost=null}V.classList.remove("moving");dropMark(null)}});
 document.addEventListener("keydown",e=>{if(e.key==="Escape"&&st&&moved){st=null;moved=false;if(ghost){ghost.remove();ghost=null}V.classList.remove("moving");dropMark(null)}})})();
/* --- nudge (pos: {dx, dy}) begin: Alt+drag a box in edit mode moves it on the 24 px grid; saved as `pos` in the YAML --- */
(()=>{if(!window.setEdit||typeof MODEL==="undefined")return;const G=24,M=480;let nu=null;
 const entry=id=>(MODEL.nodes||[]).find(n=>n.id===id)||(MODEL.divisions||[]).find(d=>d.id===id);
 const step=v=>Math.round(v/G)*G,cap=v=>Math.max(-M,Math.min(M,v));
 V.addEventListener("pointerdown",e=>{if(!(ED&&SERVER&&e.altKey)||e.button!==0)return;const g=e.target.closest&&e.target.closest("g.node");
  if(!g||g.dataset.id==="unknown"||g.dataset.id.startsWith("fold-")||!entry(g.dataset.id))return;e.stopPropagation();e.preventDefault();
  const c=V.getScreenCTM();nu={g,id:g.dataset.id,x:e.clientX,y:e.clientY,k:c?c.a:1,tf:g.getAttribute("transform"),dx:0,dy:0}},true);
 document.addEventListener("pointermove",e=>{if(!nu)return;nu.dx=step((e.clientX-nu.x)/nu.k);nu.dy=step((e.clientY-nu.y)/nu.k);
  nu.g.setAttribute("transform","translate("+nu.dx+" "+nu.dy+")"+(nu.tf?" "+nu.tf:""))});
 const back=s=>{if(s.tf)s.g.setAttribute("transform",s.tf);else s.g.removeAttribute("transform")};
 document.addEventListener("pointerup",()=>{if(!nu)return;const s=nu;nu=null;if(!s.dx&&!s.dy){back(s);return}
  const stop=ev=>{ev.stopPropagation();ev.preventDefault()};window.addEventListener("click",stop,{capture:true,once:true});setTimeout(()=>window.removeEventListener("click",stop,true),0);
  const it=entry(s.id),old=it.pos?{...it.pos}:null,p={dx:cap((old?old.dx||0:0)+s.dx),dy:cap((old?old.dy||0:0)+s.dy)};
  setEdit(I[s.id]?bucketOf(I[s.id]):"nodes",s.id,"pos",p);if(p.dx||p.dy)it.pos=p;else delete it.pos;
  if(WX){back(s);if(!relayout()){if(old)it.pos=old;else delete it.pos;note("Could not redraw; the offset appears once the edits are saved.")}}
  else note("The offset {dx: "+p.dx+", dy: "+p.dy+"} is kept with the edits; the lines are redrawn after saving.")});
 document.addEventListener("pointercancel",()=>{if(nu){back(nu);nu=null}});
 document.addEventListener("keydown",e=>{if(e.key==="Escape"&&nu){back(nu);nu=null}})})();
/* --- nudge end --- */
/* --- a11y begin: keyboard operation, labels for boxes and lines, high-contrast theme --- */
function a11yBind(){
 V.setAttribute("role","graphics-document document");/* children are interactive: not role=img */
 V.querySelectorAll("g.edge").forEach(e=>{const a=I[e.dataset.from],b=I[e.dataset.to];if(!a||!b)return;
  const o=((a.out||[]).find(x=>x.id===e.dataset.to)||{}).line||"";
  e.setAttribute("tabindex","-1");e.setAttribute("role","button");e.setAttribute("aria-label",a.label+" → "+b.label+(o?": "+o:""));
  if(!e.__a11y){e.__a11y=1;e.addEventListener("focus",()=>markEdge(e));e.addEventListener("blur",()=>unfocus())}});
 V.querySelectorAll("g.trunk").forEach(e=>{const a=I[e.dataset.source],b=I[e.dataset.to];if(!a)return;
  e.setAttribute("tabindex","-1");e.setAttribute("role","button");e.setAttribute("aria-label",a.label+" → "+(b?b.label:e.dataset.to));
  if(!e.__a11y){e.__a11y=1;e.addEventListener("focus",()=>focusOn(e.dataset.source));e.addEventListener("blur",()=>unfocus())}});
 V.querySelectorAll("g.node").forEach(n=>{const i=I[n.dataset.id];if(i&&i.kind)n.setAttribute("aria-description",i.kind)});rove()}
/* roving tabindex: the boxes are one tab stop (the last focused one, else the first), arrows move inside */
let ROVE=null;
function rove(){const ns=[...V.querySelectorAll("g.node")];if(!ns.length)return;
 let cur=ns.find(n=>n.dataset.id===ROVE)||ns[0];ROVE=cur.dataset.id;ns.forEach(n=>n.setAttribute("tabindex",n===cur?"0":"-1"));
 if(!V.__rove){V.__rove=1;V.addEventListener("focusin",e=>{const g=e.target.closest&&e.target.closest("g.node");if(!g||g.getAttribute("tabindex")==="0")return;
  V.querySelectorAll("g.node[tabindex='0']").forEach(n=>n.setAttribute("tabindex","-1"));g.setAttribute("tabindex","0");ROVE=g.dataset.id})}}
(()=>{const ng=id=>V.querySelector("g.node[data-id='"+id+"']"),live=t=>{$("live").textContent="";setTimeout(()=>{$("live").textContent=t},30)};
 const entry=id=>typeof MODEL==="undefined"?undefined:(MODEL.nodes||[]).find(n=>n.id===id)||(MODEL.divisions||[]).find(d=>d.id===id);
 const G=24,M=480,cap=v=>Math.max(-M,Math.min(M,v));let cyc={id:null,i:-1};
 const nudge=(id,dx,dy)=>{const it=entry(id);if(!it||typeof relayout!=="function")return;
  const old=it.pos?{...it.pos}:null,p={dx:cap((old?old.dx||0:0)+dx),dy:cap((old?old.dy||0:0)+dy)};
  setEdit(bucketOf(I[id]),id,"pos",p);if(p.dx||p.dy)it.pos=p;else delete it.pos;
  if(WX){if(!relayout()){if(old)it.pos=old;else delete it.pos;live("Could not redraw");return}const n=ng(id);if(n)n.focus()}
  else{const n=ng(id);if(n){if(n.__tf===undefined){n.__tf=n.getAttribute("transform")||"";n.__pb=old?{...old}:{dx:0,dy:0}}
    n.setAttribute("transform","translate("+(p.dx-n.__pb.dx)+" "+(p.dy-n.__pb.dy)+")"+(n.__tf?" "+n.__tf:""))}}
  live(I[id].label+": offset dx "+p.dx+", dy "+p.dy)};
 document.addEventListener("keydown",e=>{const t=e.target;if(!t||!t.closest||document.querySelector(".mdl:not([hidden])"))return;
  if(e.key==="Escape"&&P.contains(t)&&t.tagName!=="SELECT"&&P.dataset.k){const k=P.dataset.k;closePanel();const n=ng(k);if(n)n.focus();return}
  const ed=t.closest("g.edge,g.trunk"),efrom=ed&&(ed.dataset.from||ed.dataset.source);
  if(ed&&V.contains(ed)){if(e.ctrlKey||e.metaKey||e.altKey)return;
   if(e.key==="Enter"||e.key===" "){e.preventDefault();ed.dispatchEvent(new MouseEvent("click",{bubbles:true,detail:-1}))}
   else if(e.key==="ArrowRight"||e.key==="ArrowLeft"){const n=ng(e.key==="ArrowRight"?ed.dataset.to:efrom);if(n){e.preventDefault();n.focus()}}
   else if(e.key==="Escape"){const n=ng(efrom);closePanel();if(n)n.focus()}
   return}
  const g=t.closest("g.node");if(!g||!V.contains(g)||g!==t)return;const id=g.dataset.id;
  if(!e.ctrlKey&&!e.metaKey&&!e.altKey&&(e.key==="l"||e.key==="L")){
   const all=[...V.querySelectorAll("g.edge,g.trunk")],fr=x=>x.dataset.from||x.dataset.source,ls=[...all.filter(x=>fr(x)===id),...all.filter(x=>(x.dataset.to||"").split(" ").includes(id)&&fr(x)!==id)];
   if(!ls.length){live("No lines");return}e.preventDefault();
   cyc=cyc.id===id?cyc:{id,i:-1};cyc.i=(cyc.i+(e.key==="L"?-1:1)+ls.length)%ls.length;ls[cyc.i].focus();return}
  if(!(ED&&SERVER)||id==="unknown"||id.startsWith("fold-")||!I[id])return;
  if(!e.ctrlKey&&!e.metaKey&&!e.altKey&&(e.key==="e"||e.key==="E"||e.key==="F2")){e.preventDefault();
   show(id);if(PIN!==id)pin(id);const f=P.querySelector(".edit input,.edit textarea,.edit select");if(f)f.focus();return}
  if(e.altKey&&!e.ctrlKey&&!e.metaKey&&!e.shiftKey){const d={ArrowLeft:[-1,0],ArrowRight:[1,0],ArrowUp:[0,-1],ArrowDown:[0,1]}[e.key];
   if(d&&entry(id)){e.preventDefault();nudge(id,d[0]*G,d[1]*G)}return}
  if(!e.ctrlKey&&!e.metaKey&&!e.altKey&&e.key==="Delete"){e.preventDefault();
   ask("Delete «"+I[id].label+"» from the YAML?\nAll its lines go with it; nested boxes and sources move to the parent container, and boxes without a source become «unknown».","Delete").then(ok=>{if(ok)patch({op:"delete",id})})}});
 /* high-contrast theme */
 const KEY="atlas-diagram-contrast",R=document.documentElement,mq=matchMedia("(prefers-contrast: more)");let st=null;try{st=localStorage.getItem(KEY)}catch(x){}
 let on=st===null?mq.matches:st==="1";const b=el("button","","hc");b.type="button";b.id="hc";b.title="High contrast for the canvas and the panels (black on white, bold outlines)";$("th").after(b);
 const dark=()=>{const m=R.dataset.theme;return m==="dark"||(m!=="light"&&matchMedia("(prefers-color-scheme: dark)").matches)};
 const apply=()=>{R.dataset.contrast=on?"high":"normal";if(on&&dark())R.setAttribute("data-hcd","");else R.removeAttribute("data-hcd");
  b.textContent=on?"◐ Contrast: high":"◐ Contrast";b.setAttribute("aria-pressed",String(on))};
 b.onclick=()=>{on=!on;try{localStorage.setItem(KEY,on?"1":"0")}catch(x){}apply()};
 mq.addEventListener("change",()=>{let s=null;try{s=localStorage.getItem(KEY)}catch(x){}if(s===null){on=mq.matches;apply()}});
 matchMedia("(prefers-color-scheme: dark)").addEventListener("change",apply);$("th").addEventListener("click",apply);apply()})();
/* --- a11y end --- */
/* pan: drag the empty background with the mouse (touch scrolls by itself) */
(()=>{let pn=null;const d=$("d");d.addEventListener("pointerdown",e=>{if(e.button!==0||e.pointerType!=="mouse"||(e.target!==d&&!V.contains(e.target))||e.target.closest("g.node,g.edge,g.trunk,text,.tg,.cover"))return;pn={x:e.clientX,y:e.clientY,l:d.scrollLeft,t:d.scrollTop,wx:scrollX,wy:scrollY,m:false}});
document.addEventListener("pointermove",e=>{if(!pn)return;const dx=e.clientX-pn.x,dy=e.clientY-pn.y;if(!pn.m&&Math.hypot(dx,dy)<6)return;pn.m=true;d.scrollLeft=pn.l-dx;d.scrollTop=pn.t-dy;scrollTo(pn.wx-(dx+d.scrollLeft-pn.l),pn.wy-(dy+d.scrollTop-pn.t));V.style.cursor="grabbing"});
const stop=()=>{if(pn&&pn.m){const c=ev=>{ev.stopPropagation();ev.preventDefault()};window.addEventListener("click",c,{capture:true,once:true});setTimeout(()=>window.removeEventListener("click",c,true),0)}pn=null;V.style.cursor=""};
document.addEventListener("pointerup",stop);document.addEventListener("pointercancel",stop)})();
/* search, export, history, minimap */
(()=>{const d=$("d"),vb=()=>V.viewBox.baseVal,low=t=>(t||"").toLowerCase();
/* the matched boxes and everything on their upstream and downstream paths (the pin-path logic of walk()) */
const pathMark=ids=>{const kn=new Set(),ke=new Set(),kt=new Set();
 ids.forEach(id=>[OUT,INN].forEach(adj=>{const s=walk(id,adj);s.forEach(x=>kn.add(x));
  V.querySelectorAll("g.edge").forEach(e=>{if(s.has(e.dataset.from)&&s.has(e.dataset.to))ke.add(e)});
  V.querySelectorAll("g.trunk").forEach(t=>{if(s.has(t.dataset.source)&&t.dataset.to.split(" ").some(x=>s.has(x)))kt.add(t)})}));
 V.querySelectorAll("g.node").forEach(n=>n.classList.toggle("sqk",kn.has(n.dataset.id)));
 V.querySelectorAll("g.group").forEach(g=>g.classList.toggle("sqk",[...V.querySelectorAll("g.node.sqk")].some(n=>(n.dataset.groups||"").split(" ").includes(g.dataset.id))));
 ke.forEach(e=>e.classList.add("sqk"));kt.forEach(t=>t.classList.add("sqk"));V.classList.add("sqp")};
const doSearch=()=>{const q=low($("sq").value.trim());V.querySelectorAll(".sqh,.sqk").forEach(n=>n.classList.remove("sqh","sqk"));V.classList.remove("sqp");V.classList.toggle("sq",!!q);
 const live=$("live");if(!q){live.textContent="";return}let first=null,cnt=0;const ids=new Set();
 V.querySelectorAll("g.node,g.group").forEach(g=>{const i=I[g.dataset.id]||{};if(low(g.dataset.id+" "+i.label+" "+(i.detail||"")+" "+(i.tags||[]).join(" ")).includes(q)){g.classList.add("sqh");first=first||g;cnt++;
  if(g.matches("g.node"))ids.add(g.dataset.id);else V.querySelectorAll("g.node").forEach(n=>{if((n.dataset.groups||"").split(" ").includes(g.dataset.id))ids.add(n.dataset.id)})}});
 if(first&&$("sp").getAttribute("aria-pressed")==="true")pathMark(ids);
 live.textContent=cnt?"Found: "+cnt:"Nothing found";
 if(first){first.scrollIntoView({block:"center",inline:"center"})}};
window.doSearch=doSearch;$("sq").oninput=doSearch;
$("sp").onclick=()=>{const on=$("sp").getAttribute("aria-pressed")!=="true";$("sp").setAttribute("aria-pressed",on);doSearch()};
document.addEventListener("keydown",e=>{if(e.key==="/"&&!/INPUT|TEXTAREA|SELECT/.test((e.target||{}).tagName||"")&&!document.querySelector(".mdl:not([hidden])")){e.preventDefault();$("sq").focus()}else if(e.key==="Escape"&&e.target===$("sq")){$("sq").value="";doSearch();$("sq").blur()}
 else if((e.key==="m"||e.key==="M")&&!e.ctrlKey&&!e.metaKey&&!/INPUT|TEXTAREA|SELECT/.test((e.target||{}).tagName||"")&&!document.querySelector(".mdl:not([hidden])"))$("mm").click()});
const svgText=()=>{const c=V.cloneNode(true);if(window.uncolor)window.uncolor(V,c);c.removeAttribute("style");c.classList.remove("dim","fl","fh","sq","moving");c.querySelectorAll(".fx,.lh").forEach(n=>n.remove());c.querySelectorAll(".tg rect").forEach(r=>{r.setAttribute("fill","#fff");r.setAttribute("stroke","#6B7280")});c.querySelectorAll(".tg text").forEach(t=>{t.setAttribute("fill","#374151");t.setAttribute("font-weight","700");t.setAttribute("font-size","14");t.setAttribute("font-family","system-ui,sans-serif")});c.querySelectorAll(".sqh,.hit,.pin,.drop,.edited").forEach(n=>n.classList.remove("sqh","hit","pin","drop","edited"));
 c.setAttribute("xmlns",NS);c.setAttribute("width",vb().width);c.setAttribute("height",vb().height);
 const bg=document.createElementNS(NS,"rect");bg.setAttribute("width","100%");bg.setAttribute("height","100%");bg.setAttribute("fill","#fff");c.insertBefore(bg,c.firstChild);return new XMLSerializer().serializeToString(c)};
const save=(blob,name)=>{const a=document.createElement("a");a.href=URL.createObjectURL(blob);a.download=name;document.body.append(a);a.click();a.remove();setTimeout(()=>URL.revokeObjectURL(a.href),4000)};
const base=()=>(document.title||"diagram").replace(/[^\w\u0400-\u04FF-]+/g,"_");
$("xs").onclick=()=>save(new Blob([svgText()],{type:"image/svg+xml"}),base()+".svg");
$("xp").onclick=()=>{const img=new Image(),k=Math.min(+$("xk").value||2,16000/Math.max(vb().width,vb().height));img.onload=()=>{const c=document.createElement("canvas");c.width=Math.round(vb().width*k);c.height=Math.round(vb().height*k);window.pngSize=[c.width,c.height];c.getContext("2d").drawImage(img,0,0,c.width,c.height);c.toBlob(b=>save(b,base()+".png"))};img.setAttribute("src","data:image/svg+xml;charset=utf-8,"+encodeURIComponent(svgText()))};
const mp=document.createElement("div");mp.id="mp";mp.hidden=true;const mi=new Image(),mv=document.createElement("div");mi.alt="Diagram minimap";mp.append(mi,mv);document.body.append(mp);
const mapDraw=()=>{if(mp.hidden)return;const ar=vb().width/vb().height,h=Math.min(innerHeight*.5,220/ar);mp.style.height=h+"px";mp.style.width=h*ar+"px";mi.setAttribute("src","data:image/svg+xml;charset=utf-8,"+encodeURIComponent(svgText()));mapView()};
const mapView=()=>{if(mp.hidden)return;const w=mp.clientWidth,k=w/(vb().width*Z),r=V.getBoundingClientRect(),dr=d.getBoundingClientRect();
 mv.style.left=Math.max(0,(dr.left-r.left)*k)+"px";mv.style.top=Math.max(0,(dr.top-r.top)*k)+"px";mv.style.width=Math.min(w,dr.width*k)+"px";mv.style.height=Math.min(mp.clientHeight,dr.height*k)+"px"};
const FZ=()=>document.documentElement.classList.contains("full"),fzSet=on=>{document.documentElement.classList.toggle("full",on);$("fz").setAttribute("aria-pressed",on);$("fzx").hidden=!on;const r=document.documentElement;try{if(on&&r.requestFullscreen&&!document.fullscreenElement)r.requestFullscreen().catch(()=>{});else if(!on&&document.fullscreenElement)document.exitFullscreen().catch(()=>{})}catch(e){}if(window.mapView)mapView();(on?$("fzx"):$("fz")).focus()};
$("fz").onclick=()=>fzSet(!FZ());$("fzx").onclick=()=>fzSet(false);
const pm=$("pm"),pmUpd=()=>{const more=P.scrollHeight-P.clientHeight>6&&P.scrollTop+P.clientHeight<P.scrollHeight-6&&!P.classList.contains("min");pm.hidden=!more;if(more)pm.style.bottom=(innerHeight-P.getBoundingClientRect().top+8)+"px"};
pm.onclick=()=>P.scrollBy({top:Math.max(80,P.clientHeight*.8),behavior:"smooth"});P.addEventListener("scroll",pmUpd);addEventListener("resize",pmUpd);new MutationObserver(()=>{P.scrollTop=P.scrollTop;pmUpd()}).observe(P,{childList:true,subtree:true,attributes:true,attributeFilter:["class"]});setTimeout(pmUpd,0);
document.addEventListener("fullscreenchange",()=>{if(!document.fullscreenElement&&FZ())fzSet(false)});
document.addEventListener("keydown",e=>{if(e.ctrlKey||e.metaKey||e.altKey||/INPUT|TEXTAREA|SELECT/.test((e.target||{}).tagName||"")||document.querySelector(".mdl:not([hidden])"))return;if(e.key==="z"||e.key==="Z")fzSet(!FZ());else if(e.key==="Escape"&&FZ()&&!document.fullscreenElement)fzSet(false)});
window.mapDraw=mapDraw;$("mm").onclick=()=>{mp.hidden=!mp.hidden;mapDraw()};d.addEventListener("scroll",mapView);addEventListener("resize",mapView);
const mapTo=e=>{const r=mp.getBoundingClientRect(),k=vb().width*Z/r.width;d.scrollLeft=(e.clientX-r.left)*k-d.clientWidth/2+(V.getBoundingClientRect().left-d.getBoundingClientRect().left+d.scrollLeft);d.scrollTop=(e.clientY-r.top)*k-d.clientHeight/2+(V.getBoundingClientRect().top-d.getBoundingClientRect().top+d.scrollTop)};
let md=false;mp.onpointerdown=e=>{md=true;try{mp.setPointerCapture(e.pointerId)}catch(x){}e.preventDefault();mapTo(e)};mp.onpointermove=e=>{if(md)mapTo(e)};mp.onpointerup=mp.onpointercancel=()=>{md=false};
if(SERVER){$("ud").hidden=false;$("rd").hidden=false;const hist=async u=>{const r=await call("POST",u,"");if(r.ok)location.reload();else note(r.text)};
 $("ud").onclick=()=>hist("/undo");$("rd").onclick=()=>hist("/redo");
 document.addEventListener("keydown",e=>{if(!(e.ctrlKey||e.metaKey)||/INPUT|TEXTAREA|SELECT/.test((e.target||{}).tagName||"")||document.querySelector(".mdl:not([hidden])"))return;const k=e.key.toLowerCase();if(k==="z"&&!e.shiftKey){e.preventDefault();$("ud").click()}else if(k==="y"||(k==="z"&&e.shiftKey)){e.preventDefault();$("rd").click()}})}})();
/* BEGIN compare with a git revision (serve only; GET /diff) */
if(SERVER){const cb=el("button","⇄ Compare","");cb.type="button";cb.id="cmp";cb.title="Compare the model with a git version: added, removed, changed";
 const ci=el("input");ci.type="search";ci.id="cmr";ci.value="HEAD";ci.size=8;ci.setAttribute("aria-label","Git revision");ci.title="Git revision: HEAD, a branch, a tag or a commit";
 $("fv").after(cb);cb.after(ci);let SV=null;
 const back=()=>{if(!SV)return;V.textContent="";V.append(SV.nodes);if(SV.vb)V.setAttribute("viewBox",SV.vb);else V.removeAttribute("viewBox");P.textContent="";P.append(SV.panel);P.className=SV.pc;if(SV.k)P.dataset.k=SV.k;
  W0=SV.w0;zoom(Z);SV=null;cb.textContent="⇄ Compare";cb.setAttribute("aria-pressed","false");ci.disabled=false;$("live").textContent="Normal view"};
 cb.setAttribute("aria-pressed","false");
 const sym={"+":"+","-":"−","~":"~"};
 const listPanel=(d)=>{P.textContent="";P.className="";delete P.dataset.k;const bk=el("button","← Back to the model","lnk");bk.type="button";bk.onclick=back;P.append(bk);
  P.append(el("b","Compared with "+d.rev+": changes "+d.count));
  if(!d.count){P.append(el("div","The models are the same."));return}
  const ul=el("ul",undefined,"dflist");ul.style.cssText="list-style:none;padding:0;margin:8px 0;font:13px ui-monospace,monospace;white-space:pre-wrap";
  d.text.split("\n").filter(Boolean).forEach(l=>{const li=el("li",sym[l[0]]!==undefined?sym[l[0]]+l.slice(1):l);li.style.cssText="margin:3px 0;padding-left:4px;border-left:4px solid "+(l[0]==="+"?"#1b7f3b":l[0]==="-"?"#b42318":"#b7791f");ul.append(li)});P.append(ul)};
 cb.onclick=async()=>{if(SV){back();return}
  if(ED){note("Turn editing off first");return}
  cb.disabled=true;const rev=ci.value.trim()||"HEAD";
  try{const r=await fetch("/diff?t="+encodeURIComponent(SERVER)+"&rev="+encodeURIComponent(rev)),t=await r.text();
   if(!r.ok){note("Could not compare: "+t);return}
   const d=JSON.parse(t),s=new DOMParser().parseFromString(d.svg,"image/svg+xml").documentElement;
   if(!s||s.nodeName!=="svg"){note("Could not compare: no picture");return}
   const nodes=document.createDocumentFragment();while(V.firstChild)nodes.append(V.firstChild);
   const panel=document.createDocumentFragment();while(P.firstChild)panel.append(P.firstChild);
   SV={nodes,panel,pc:P.className,k:P.dataset.k,vb:V.getAttribute("viewBox"),w0:W0};
   [...s.childNodes].forEach(c=>V.append(document.importNode(c,true)));V.setAttribute("viewBox",s.getAttribute("viewBox"));
   W0=V.viewBox.baseVal.width;zoom(Z);listPanel(d);cb.textContent="↩ Normal view";cb.setAttribute("aria-pressed","true");ci.disabled=true;$("live").textContent="Comparison: changes "+d.count;
  }catch(e){note("The server does not respond: "+e)}finally{cb.disabled=false}};
 ci.onkeydown=e=>{if(e.key==="Enter"){e.preventDefault();cb.click()}};}
/* END compare with a git revision */
/* lines: hover, click */
function edgeInfo(e){const a=I[e.dataset.from],b=I[e.dataset.to];if(!a||!b)return null;const o=(a.out||[]).find(x=>x.id===e.dataset.to)||{};return {a,b,line:o.line||"",covered:e.dataset.covered==="1",o}}
function edgeTip(e,x,y){const d=edgeInfo(e);if(!d)return;T.textContent="";T.append(el("b",d.a.label+" → "+d.b.label));if(d.line)T.append(el("div",d.line));{const n=edgesAt(x,y).length;T.append(el("div",n>1?"Lines here: "+n+", click to choose one":"Click to open the line","gl"))}
 T.hidden=false;T.style.left="0";T.style.top="0";const r=T.getBoundingClientRect();T.style.left=Math.min(x+14,innerWidth-r.width-8)+"px";T.style.top=Math.min(y+14,innerHeight-r.height-8)+"px"}
function showEdge(e){const d=edgeInfo(e);if(!d)return;P.textContent="";delete P.dataset.k;
 {const x=el("button","✕","pclose");x.type="button";x.title="Close (Esc)";x.setAttribute("aria-label","Close");x.onclick=closePanel;P.append(x)}
 P.append(el("b","Line: "+d.a.label+" → "+d.b.label,"ptitle tr"));
 const m=el("div",undefined,"meta");if(d.line)m.append(chip(d.line));P.append(m);
 const r=el("div",undefined,"row");[["From",e.dataset.from],["To",e.dataset.to]].forEach(([t,id])=>{const bt=el("button",I[id].label,"chip");bt.type="button";bt.onclick=()=>go(id);r.append(el("span",t,"rl"),bt)});P.append(r);
 if(ED&&d.o.key){const l=linkList("Edit the line",[d.o],true);if(l)P.append(l)}}
function edgesAt(x,y){const out=[];document.elementsFromPoint(x,y).forEach(h=>{const g=h.closest&&h.closest("g.edge");if(g&&!out.includes(g))out.push(g)});return out}
function showEdges(list){P.textContent="";delete P.dataset.k;
 {const x=el("button","✕","pclose");x.type="button";x.title="Close (Esc)";x.setAttribute("aria-label","Close");x.onclick=closePanel;P.append(x)}
 P.append(el("b","Lines meeting here: "+list.length,"ptitle tr"));P.append(el("div","Choose a line.","note"));
 list.forEach(e=>{const d=edgeInfo(e);if(!d)return;const b=el("button",d.a.label+" → "+d.b.label+(d.line?" · "+d.line:""),"lnk");b.type="button";b.style.display="block";b.style.margin="6px 0";b.onclick=()=>{showEdge(e);pinEdge(e)};P.append(b)})}
function pinEdge(e){V.querySelectorAll("g.edge.epin").forEach(x=>x.classList.remove("epin"));if(EP===e){EP=null}else{EP=e;e.classList.add("epin");PIN=null;V.querySelectorAll("g.node").forEach(n=>n.classList.remove("pin"))}unfocus()}
function bindEdges(){V.querySelectorAll("g.edge").forEach(e=>{const pl=e.querySelector("path.ln");if(pl){const h=pl.cloneNode();h.setAttribute("class","lh");["stroke","stroke-width","marker-end"].forEach(a=>h.removeAttribute(a));e.append(h)}
 e.addEventListener("mouseenter",ev=>{markEdge(e);edgeTip(e,ev.clientX,ev.clientY)});
 e.addEventListener("mousemove",ev=>edgeTip(e,ev.clientX,ev.clientY));
 e.addEventListener("mouseleave",()=>{unfocus();T.hidden=true});
 e.addEventListener("click",ev=>{const all=edgesAt(ev.clientX,ev.clientY);if(all.length>1&&ev.detail!==-1){showEdges(all)}else if(EP===e){closePanel()}else{showEdge(e);pinEdge(e)}})});}
function bindTrunks(){V.querySelectorAll("g.trunk").forEach(t=>{t.querySelectorAll(":scope>g:first-child>path").forEach(pa=>{const h=pa.cloneNode();h.setAttribute("class","lh");t.append(h)});
 const sid=t.dataset.source;
 t.addEventListener("mouseenter",ev=>{focusOn(sid);tip(sid,ev.clientX,ev.clientY)});
 t.addEventListener("mousemove",ev=>tip(sid,ev.clientX,ev.clientY));
 t.addEventListener("mouseleave",()=>{unfocus();T.hidden=true});
 t.addEventListener("click",()=>{show(sid);if(V.querySelector("g.node[data-id='"+sid+"']"))pin(sid)})});}
/* filters */
function kept(){const s=new Set(),d=$("fd").value,q=$("fq").value.trim().toLowerCase();let on=false;
 if(d){on=true;const roots=[d];TR.forEach(([a,bs])=>{if(a===d)bs.forEach(b=>roots.push(b))});roots.forEach(r=>walk(r,OUT).forEach(x=>s.add(x)))}
 if(q){const m=new Set();V.querySelectorAll("g.node").forEach(n=>{if((n.getAttribute("aria-label")||"").toLowerCase().includes(q))m.add(n.dataset.id)});
  [...m].forEach(id=>near(id).forEach(x=>m.add(x)));
  if(on){[...s].forEach(x=>{if(!m.has(x))s.delete(x)})}else m.forEach(x=>s.add(x));on=true}
 return on?s:null}
/* a hop is drawn only over a line that is lit: with a filter, hops over hidden lines are dropped from the path */
const HOP=/H-?[\d.]+a5,5 0 0 [01] -?\d+,0/g;
function hops(s){V.querySelectorAll("path[data-hops]").forEach(p=>{const o=p.dataset.hops;if(!o)return;
 if(p.dataset.d0===undefined)p.dataset.d0=p.getAttribute("d");const ow=o.split(" ");let i=0;
 p.setAttribute("d",p.dataset.d0.replace(HOP,m=>{const k=ow[i++];return !s||s.has(k)?m:""}))})}
function applyFilter(){const s=kept();V.classList.toggle("fl",!!s);V.classList.toggle("fh",!!s&&$("fx").checked);
 V.querySelectorAll("g.node").forEach(n=>n.classList.toggle("keep",!!s&&s.has(n.dataset.id)));
 V.querySelectorAll("g.edge").forEach(e=>e.classList.toggle("keep",!!s&&s.has(e.dataset.from)&&s.has(e.dataset.to)));
 V.querySelectorAll("g.trunk").forEach(t=>t.classList.toggle("keep",!!s&&s.has(t.dataset.source)&&t.dataset.to.split(" ").some(x=>s.has(x))));
 hops(s);
 $("fn").textContent=s?"Shown: "+V.querySelectorAll("g.node.keep").length+" / "+V.querySelectorAll("g.node").length:""}
["fd","fq","fx"].forEach(id=>$(id).addEventListener("input",applyFilter));
$("fr").onclick=()=>{$("fd").value="";$("fq").value="";$("fx").checked=false;PIN=null;applyFilter();unfocus()};
/* containers: fold in place */
let GR=[],COV={};const CL=new Set();
function ancestors(id){const a=[];let g=V.querySelector("g.group[data-id='"+id+"']");while(g&&g.dataset.parent){a.push(g.dataset.parent);g=V.querySelector("g.group[data-id='"+g.dataset.parent+"']")}return a}
function foldedBy(ids){return ids.find(x=>CL.has(x))}
function render(){
 GR.forEach(g=>{const id=g.dataset.id,anc=ancestors(id),hid=anc.some(x=>CL.has(x));g.style.display=hid?"none":"";
  const tg=g.querySelector(".tg text");if(tg)tg.textContent=CL.has(id)?"+":"−";
  const c=COV[id];if(c){const on=CL.has(id)&&!hid;if(on)c.hint();c.style.display=on?"":"none"}});
 const nodeHid={};
 V.querySelectorAll("g.node").forEach(n=>{const gs=(n.dataset.groups||"").split(" ").filter(Boolean),h=gs.some(x=>CL.has(x));nodeHid[n.dataset.id]=h;n.style.display=h?"none":""});
 V.querySelectorAll("g.edge").forEach(e=>{e.style.display=nodeHid[e.dataset.from]&&nodeHid[e.dataset.to]?"none":""});
 V.querySelectorAll("g.trunk").forEach(t=>{const all=t.dataset.to.split(" ").every(x=>nodeHid[x]);t.style.display=nodeHid[t.dataset.source]&&all?"none":""});
 $("fo").textContent=(WX?FOLD.length:CL.size)?"Expand all":"Collapse all";hsync();if(TV)buildTable()}
function toggle(id){if(WX){foldTo(FOLD.includes(id)?FOLD.filter(x=>x!==id):[...FOLD,id]);return}if(CL.has(id))CL.delete(id);else CL.add(id);render()}
function bindFold(){GR=[...V.querySelectorAll("g.group")];COV={};GR.forEach(g=>{const r=g.querySelector("rect"),x=+r.getAttribute("x"),y=+r.getAttribute("y"),w=+r.getAttribute("width"),h=+r.getAttribute("height");
 const id=g.dataset.id,lab=g.getAttribute("aria-label");
 const t=document.createElementNS(NS,"g");t.setAttribute("class","tg");t.setAttribute("tabindex","0");t.setAttribute("role","button");t.setAttribute("aria-label","Collapse or expand: "+lab);
 const b=document.createElementNS(NS,"rect");[["x",x+w-26],["y",y+4],["width",20],["height",18],["rx",4]].forEach(([k,v])=>b.setAttribute(k,v));
 const tx=document.createElementNS(NS,"text");tx.setAttribute("x",x+w-16);tx.setAttribute("y",y+18);tx.setAttribute("text-anchor","middle");tx.textContent="−";
 t.append(b,tx);g.append(t);
 t.addEventListener("click",e=>{e.stopPropagation();toggle(id)});
 t.addEventListener("keydown",e=>{if(e.key==="Enter"||e.key===" "){e.preventDefault();e.stopPropagation();toggle(id)}});
 const n=(g.dataset.depth|0),cov=document.createElementNS(NS,"g");cov.setAttribute("class","cover");cov.setAttribute("tabindex","0");cov.setAttribute("role","button");cov.setAttribute("aria-label","Expand: "+lab);cov.style.display="none";
 const cr=document.createElementNS(NS,"rect");[["x",x],["y",y],["width",w],["height",h],["rx",10]].forEach(([k,v])=>cr.setAttribute(k,v));
 const hd=(g.querySelector(":scope > text")||{}).textContent||lab,m=/^(.*?)\s*·\s*(\d+)\s*$/.exec(hd),nm=m?m[1]:hd,cnt=m?m[2]:"";
 const ct=document.createElementNS(NS,"text");ct.setAttribute("x",x+10);ct.setAttribute("y",y+20);
 const per=Math.max(6,Math.floor((w-20)/6.8)),ls=[];let cur="▸";
 nm.split(/\s+/).forEach(wd=>{if((cur+" "+wd).length>per&&cur!=="▸"){ls.push(cur);cur=wd}else cur+=" "+wd});ls.push(cur);
 /* the canvas pass cannot inflect a count: the hint is written in the canvas language of the moment, and again at
    each collapse, because the first covers are made before the language script has run */
 const hint=()=>{const uk=window.atlasLang&&(w=>(w[1]==="auto"?w[0]:w[1])==="uk")(atlasLang.get());
  return uk?(cnt?cnt+" "+(+cnt%10===1&&+cnt%100!==11?"рамка":(+cnt%10>1&&+cnt%10<5&&(+cnt%100<10||+cnt%100>20)?"рамки":"рамок"))+" · ":"")+"розгорнути":(cnt?cnt+(+cnt===1?" box":" boxes")+" · ":"")+"expand"};
 ls.push(hint());
 ls.forEach((t,k)=>{const sp=document.createElementNS(NS,"tspan");sp.setAttribute("x",x+10);sp.setAttribute("dy",k?15:0);if(k===ls.length-1){sp.setAttribute("class","hint");cov.hint=()=>{sp.textContent=hint()}}sp.textContent=t;ct.append(sp)});
 const ti=document.createElementNS(NS,"title");ti.textContent=lab+" — collapsed, click to expand";
 cr.setAttribute("height",Math.min(h,ls.length*15+14));
 cov.append(cr,ct,ti);COV[id]=cov;
 cov.addEventListener("click",()=>toggle(id));cov.addEventListener("keydown",e=>{if(e.key==="Enter"||e.key===" "){e.preventDefault();toggle(id)}})});
{const first=V.querySelector("g.node");GR.forEach(g=>V.insertBefore(COV[g.dataset.id],first))}}
$("fo").onclick=()=>{if(WX){foldTo(FOLD.length?[]:GINFO.filter(g=>!g.parent).map(g=>g.id));return}if(CL.size)CL.clear();else GR.forEach(g=>{if(!g.dataset.parent)CL.add(g.dataset.id)});render()};
$("f1").onclick=()=>{if(WX){foldTo(GINFO.filter(g=>g.parent).map(g=>g.id));return}GR.forEach(g=>{if(!g.dataset.parent)CL.delete(g.dataset.id);else CL.add(g.dataset.id)});render()};
/* flow animation */
const RM=matchMedia("(prefers-reduced-motion: reduce)");
$("ff").onclick=()=>{const on=!V.classList.contains("flow");V.classList.toggle("flow",on);$("ff").setAttribute("aria-pressed",on);
 lbl($("ff"),on?"pause":"play","Flow");$("fn").textContent=on&&RM.matches?"Animation is off in the system (reduced motion).":$("fn").textContent}
if(!RM.matches&&!$("ff").hidden)$("ff").click();
if(GLS.length||SERVER){$("fg").hidden=false;$("fg").onclick=()=>{if(P.dataset.k==="_model")closePanel();else show("_model")}}

document.addEventListener("keydown",e=>{if(e.key==="Escape"){T.hidden=true;PIN=null;V.querySelectorAll("g.node").forEach(n=>n.classList.remove("pin"));V.classList.remove("dim")}});
const sel=$("fd");F.forEach(f=>{const o=el("option",f.label);o.value=f.id;sel.append(o)});
{const A=(I._model&&I._model.attachments)||[];if(A.length){const b=$("fa");b.hidden=false;lbl(b,"clip","Attachments ("+A.length+")");b.onclick=()=>show("_model")}}
$("zm").onclick=()=>{const z=$("z"),o=z.classList.toggle("open");$("zm").setAttribute("aria-expanded",o)};
if(hid())show(hid());
else if(!EMBED&&innerWidth>700&&I._model&&I._model.attachments&&I._model.attachments.length){show("_model")}
/* relayout in the browser: the same Rust (validate, fold, layout, svg) as the CLI, compiled to WebAssembly */
let WX=null,FOLD=[];
const GINFO=[...V.querySelectorAll("g.group")].map(g=>({id:g.dataset.id,parent:g.dataset.parent||""}));
function sum(s){let h=2166136261;for(const b of new TextEncoder().encode(s))h=Math.imul(h^b,16777619)>>>0;return h.toString(16).padStart(8,"0")}
function wasmRender(req){const enc=new TextEncoder().encode(JSON.stringify(req)),p=WX.alloc(enc.length);
 new Uint8Array(WX.memory.buffer,p,enc.length).set(enc);const r=WX.render(p,enc.length);WX.dealloc(p,enc.length);
 const ptr=Number(r>>32n),len=Number(r&0xffffffffn),out=new TextDecoder().decode(new Uint8Array(WX.memory.buffer,ptr,len).slice());WX.dealloc(ptr,len);return JSON.parse(out)}
function foldInfo(){FOLD.forEach(g=>["fold-"+g,"fold-"+g+":src"].forEach(f=>{if(!I[f]&&I[g])I[f]={...I[g],label:(I[g].icon?I[g].icon+" ":"")+I[g].label+" · collapsed",_fold:g,in:[],out:[],parts:[],attachments:[]}}))}
let DENS="normal";
function lineEnd(id){return !!I[id]&&I[id].kind!=="Source"&&I[id].kind!=="Container"&&!id.startsWith("fold-")}
function relayout(){const r=wasmRender({model:MODEL,view:VIEW,hide:[],fold:FOLD,density:DENS,orientation:ORI});
 if(!r.ok){$("fn").textContent="Could not redraw: "+r.error;return false}
 setWarn(r.warnings||[]);/* warnings badge: share.js */
 const d=new DOMParser().parseFromString(r.svg,"image/svg+xml").documentElement;
 ["viewBox","width","height"].forEach(a=>{if(d.hasAttribute(a))V.setAttribute(a,d.getAttribute(a))});
 V.replaceChildren(...[...d.childNodes].map(n=>document.importNode(n,true)));
 W0=V.viewBox.baseVal.width;zoom(Z);foldInfo();PIN=null;EP=null;V.classList.remove("dim");bind();applyFilter();marks();render();if($("sq").value)doSearch();mapDraw();if(TV)buildTable();return true}
function foldTo(list){FOLD=list;if(relayout()){$("fo").textContent=FOLD.length?"Expand all":"Collapse all"}}
if(typeof WASM!=="undefined"&&WASM){
 WebAssembly.compile(Uint8Array.fromBase64?Uint8Array.fromBase64(WASM):Uint8Array.from(atob(WASM),c=>c.charCodeAt(0))).then(mod=>{const imp={};/* the module needs no host calls; stub whatever its dependencies declare */
  WebAssembly.Module.imports(mod).forEach(i=>{(imp[i.module]=imp[i.module]||{})[i.name]=()=>{throw new Error("wasm import "+i.name)}});
  return WebAssembly.instantiate(mod,imp)}).then(m=>{WX=m.exports;
  const r=wasmRender({model:MODEL,view:VIEW,hide:[],fold:[],orientation:ORI0});
  if(!r.ok||sum(r.svg)!==SVG_SUM){WX=null;$("fn").textContent="The embedded wasm is outdated: redrawing is off (build: just wasm-build)";wasmReady(false)}
  else{document.body.classList.add("wasm");$("ob").hidden=!!(I._model&&I._model.oneLayout);wasmReady(true)}}).catch(e=>{WX=null;console.warn("wasm",e);wasmReady(false)})}
else wasmReady(false);
function fxBuild(){V.querySelectorAll(".fx").forEach(x=>x.remove());
 V.querySelectorAll("g.edge path.ln:not([stroke-dasharray]),g.trunk>g:first-child>path:not([stroke-dasharray])").forEach(p=>{const c=p.cloneNode();c.setAttribute("class","fx");["stroke","stroke-width","marker-end","stroke-linejoin"].forEach(a=>c.removeAttribute(a));p.after(c)})}
function bind(){index();bindNodes();bindEdges();bindTrunks();fxBuild();bindFold();a11yBind();V.querySelectorAll("g.node").forEach((n,k)=>{n.style.animationDelay=Math.min(k*18,500)+"ms"})}
bind();
render();
"##;

/// Keyboard focus for the lines and the high-contrast theme (toolbar «◐ Contrast»; `html[data-contrast=high]`, white on
/// black with `data-hcd`). Colours are tokens: text/background 21:1, accent 8.6:1 or better; shapes keep their outline
/// forms and dash patterns, so the picture reads in black and white too.
const STYLE_A11Y: &str = "\
.edge:focus{outline:none}.edge:focus-visible path.ln{stroke-width:5!important;filter:drop-shadow(0 0 3px #0072B2)}\
html[data-contrast=high]{--hb:#fff;--hf:#000;--ha:#0000CC;--hg:#FFE600;color-scheme:light}\
html[data-contrast=high][data-hcd]{--hb:#000;--hf:#fff;--ha:#FFFF00;--hg:#FFFF00;color-scheme:dark}\
html[data-contrast=high] body,html[data-contrast=high] #d,html[data-contrast=high] #d[data-w]{background:var(--hb)!important;background-image:none!important;color:var(--hf)!important}\
html[data-contrast=high] :is(#z,#p,#t,.mdl .yb,#y .yb,#a .yb,.chip,.part,#tbl,pre,.tag,.atext,.mdl-note){background:var(--hb)!important;color:var(--hf)!important;border-color:var(--hf)!important;box-shadow:none!important}\
html[data-contrast=high] #p{border-top:3px solid var(--hf)!important}html[data-contrast=high] #z{border-bottom:3px solid var(--hf)!important}\
html[data-contrast=high] :is(.note,.gl,#fn,.mdl small,.mdl .note,.meta,.detail,.rl){color:var(--hf)!important}\
html[data-contrast=high] :is(button,select,input,textarea){background:var(--hb)!important;color:var(--hf)!important;border:2px solid var(--hf)!important;box-shadow:none!important}\
html[data-contrast=high] button:hover:not(:disabled),html[data-contrast=high] #z button[aria-pressed=true],html[data-contrast=high] #z button[aria-expanded=true],html[data-contrast=high] button#fs,html[data-contrast=high] .mdl .go{background:var(--hf)!important;color:var(--hb)!important;border-color:var(--hf)!important}\
html[data-contrast=high] :is(button,select,input,textarea,a,#d):focus-visible{outline:4px solid var(--ha)!important;outline-offset:2px!important;box-shadow:0 0 0 2px var(--hb)!important}\
html[data-contrast=high] a,html[data-contrast=high] #p a{color:var(--ha)!important;text-decoration:underline}\
html[data-contrast=high] #p button.lnk.danger,html[data-contrast=high] button.danger{border-style:dashed!important}\
html[data-contrast=high] #d svg :is(text,tspan){fill:var(--hf)!important;stroke:none!important}\
html[data-contrast=high] #d svg :is(.node,.group,.legend,.clip)>:is(rect,path,polygon,ellipse,circle):not(.lh){fill:var(--hb)!important;stroke:var(--hf)!important;stroke-width:3px!important}\
html[data-contrast=high] #d svg .group>rect{fill:none!important;stroke-width:2px!important}\
html[data-contrast=high] #d svg :is(.edge,.trunk) :is(path,polyline,line):not(.lh):not(.fx){stroke:var(--hf)!important;stroke-width:max(2.5px,1px)!important}\
html[data-contrast=high] #d svg :is(.edge,.trunk) :is(polygon,circle){fill:var(--hf)!important;stroke:var(--hf)!important}\
html[data-contrast=high] #d svg marker *{fill:var(--hf)!important;stroke:var(--hf)!important}\
html[data-contrast=high] #d svg .node:focus-visible>:is(rect,path,polygon,ellipse,circle):not(.lh),html[data-contrast=high] #d svg .node.pin>:is(rect,path,polygon,ellipse,circle):not(.lh){stroke:var(--ha)!important;stroke-width:6px!important}\
html[data-contrast=high] #d svg .edge:focus-visible path.ln,html[data-contrast=high] #d svg .edge.hit path.ln{stroke:var(--ha)!important;stroke-width:6px!important;filter:none}\
html[data-contrast=high] #d svg.dim .node,html[data-contrast=high] #d svg.dim .edge,html[data-contrast=high] #d svg.dim .trunk{opacity:.5}\
html[data-contrast=high] .tg rect,html[data-contrast=high] .cover rect{fill:var(--hb)!important;stroke:var(--hf)!important}\
@media (forced-colors:active){#d svg :is(.node,.group,.legend,.clip)>:is(rect,path,polygon,ellipse,circle):not(.lh){fill:Canvas;stroke:CanvasText;stroke-width:2px}\
#d svg .group>rect{fill:none}#d svg :is(text,tspan){fill:CanvasText;stroke:none}\
#d svg :is(.edge,.trunk) :is(path,polyline,line):not(.lh):not(.fx){stroke:CanvasText}#d svg :is(.edge,.trunk) :is(polygon,circle),#d svg marker *{fill:CanvasText;stroke:CanvasText}\
#d svg .node:focus-visible>:is(rect,path,polygon,ellipse,circle):not(.lh),#d svg .node.pin>:is(rect,path,polygon,ellipse,circle):not(.lh){stroke:Highlight;stroke-width:6px}\
#d svg .edge:focus-visible path.ln,#d svg .edge.hit path.ln{stroke:Highlight;stroke-width:6px;filter:none}\
#d svg .node:focus,#d svg .edge:focus,#d svg .tg:focus,#d svg .cover:focus,#d:focus-visible{outline:2px solid Highlight}\
html[data-contrast=high] #d svg :is(.node,.group)>:is(rect,path,polygon){stroke:CanvasText!important;fill:Canvas!important}}";

/// One look for every button and field (toolbar, panel, dialogs), light and dark.
const STYLE_CONTROLS: &str = "\
#z label[hidden]{display:none}svg.ic{width:1em;height:1em;vertical-align:-.15em;flex:none;overflow:visible}\
.detail code,.td code{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:.92em;background:rgba(127,127,127,.16);padding:0 3px;border-radius:3px}\
button,select,input[type=search],input[type=text],input[type=url],input[type=file],textarea,#p input,#p select,#p textarea{font:inherit;color:inherit;background:#fff;border:1px solid #AEB6BF;border-radius:8px;padding:6px 12px;box-sizing:border-box;transition:background .15s,border-color .15s,box-shadow .15s}\
select{padding-right:6px}input[type=search],input[type=text],input[type=url],textarea,#p input:not([type=checkbox]):not([type=file]),#p textarea{padding:6px 10px}\
button{cursor:pointer}button:hover:not(:disabled){background:#EEF2F6;border-color:#6B7280}button:active:not(:disabled){background:#E1E7EE}button:disabled{opacity:.5;cursor:default}\
button:focus-visible,select:focus-visible,input:focus-visible,textarea:focus-visible{outline:3px solid #0072B2;outline-offset:2px;border-color:#0B5CAD}\
input[type=checkbox]{accent-color:#0B5CAD;cursor:pointer}\
#z button[aria-pressed=true],#z button[aria-expanded=true]{background:#0B5CAD;border-color:#0B5CAD;color:#fff}\
#z .grp button{min-height:40px}#z button#fs{background:#0B5CAD;border-color:#0B5CAD;color:#fff}#z button#fs:hover{background:#094A8C}\
#p button.lnk{min-height:32px;padding:3px 12px;border-radius:16px;margin:2px 2px 2px 0}#p button.lnk:hover{background:#E1ECF7;border-color:#0B5CAD}\
#p button.lnk.danger,button.danger{color:#B42318;border-color:#E3A9A3;background:#fff}#p button.lnk.danger:hover,button.danger:hover:not(:disabled){background:#FDECEA;border-color:#B42318}\
#p label{display:block;margin:8px 0}#p label>input:not([type=checkbox]),#p label>textarea,#p label>select{display:block;width:100%;margin-top:3px}#p textarea{min-height:5em;resize:vertical}\
#p input[type=checkbox]{width:18px;height:18px;vertical-align:middle;margin-right:6px}\
.pclose{border-radius:50%;padding:0;line-height:1}\
.mdl input,.mdl select,.mdl textarea{background:#fff;color:#111;border:1px solid #AEB6BF;border-radius:8px;padding:8px 10px}.mdl textarea{min-height:5em;resize:vertical}\
.mdl .yb{border-radius:12px;box-shadow:0 12px 40px #0006;padding:16px 20px}.mdl .row{justify-content:flex-end;gap:8px;margin-top:14px}\
g.drop>rect:first-of-type,g.drop>path:first-of-type,g.drop>title+:is(rect,path,polygon){stroke:#0B5CAD!important;stroke-width:4!important;stroke-dasharray:none!important;filter:drop-shadow(0 0 6px #0B5CAD99)}svg.moving .node{cursor:grabbing}#p .edsave{margin-top:10px;min-height:40px}#p .edsave:not(:disabled){background:#0B5CAD;border-color:#0B5CAD;color:#fff}svg.ed g.node{touch-action:none;cursor:grab}button.stale{background:#F59E0B!important;border-color:#B45309!important;color:#111!important;animation:nudge 1.4s ease-in-out infinite}@keyframes nudge{50%{box-shadow:0 0 0 4px #F59E0B66}}.ghost{position:fixed;z-index:20;pointer-events:none;background:#0B5CAD;color:#fff;padding:4px 10px;border-radius:14px;font-size:14px;box-shadow:0 4px 14px #0006;max-width:260px;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.mdl .go:hover:not(:disabled){background:#094A8C;border-color:#094A8C}.mdl .danger:hover:not(:disabled){background:#8E1B12;border-color:#8E1B12}\
@media (prefers-color-scheme:dark){\
button,select,input[type=search],input[type=text],input[type=url],input[type=file],textarea,#p input,#p select,#p textarea{background:#0d1117;color:#e6edf3;border-color:#4b5563}\
button:hover:not(:disabled){background:#1f2937;border-color:#9ca3af}button:active:not(:disabled){background:#111827}\
button:focus-visible,select:focus-visible,input:focus-visible,textarea:focus-visible{outline-color:#58a6ff;border-color:#58a6ff}\
#p button.lnk:hover{background:#12263f;border-color:#58a6ff}#p button.lnk.danger,button.danger{color:#ff8b82;border-color:#7a2d27;background:#0d1117}#p button.lnk.danger:hover,button.danger:hover:not(:disabled){background:#3a1613;border-color:#ff8b82}\
.mdl .mdl-note{color:#aaa}\
.yb,.mdl .yb{background:#161b22;color:#e6edf3;box-shadow:0 12px 40px #000a}\
.mdl input,.mdl select,.mdl textarea,#yt,#a input,#a select,#a textarea{background:#0d1117;color:#e6edf3;border-color:#4b5563}\
.mdl small,.mdl .note{color:#9aa4b2}.mdl button,#a button,#y button{background:#21262d;color:#e6edf3;border-color:#4b5563}.mdl .go,.mdl .go:hover:not(:disabled){background:#1f6feb;border-color:#1f6feb;color:#fff}\
#ym,#am,.mdl pre{background:#3a1613;color:#ffb4ab}.mdl .danger{background:#da3633;border-color:#da3633;color:#fff}}";

const STYLE: &str = "#a{position:fixed;inset:0;z-index:9;background:rgba(0,0,0,.45);display:flex;align-items:center;justify-content:center}#a[hidden]{display:none}#a button,#a select,#a input,#a textarea{font:inherit;min-height:40px}#a label{display:block;margin:4px 0}#a label.chk{display:flex;align-items:center;gap:6px}#a [hidden]{display:none}#am{color:#B42318;background:#FDECEA;white-space:pre-wrap}.danger{color:#B42318;border-color:#B42318}#fk[aria-pressed=true]{outline:3px solid #0072B2}#y{position:fixed;inset:0;z-index:9;background:rgba(0,0,0,.45);display:flex;align-items:center;justify-content:center}#y[hidden]{display:none}.yb{background:#fff;color:#111;width:min(1000px,96vw);max-height:92vh;padding:12px 16px;display:flex;flex-direction:column;gap:8px;border-radius:8px}#yt{flex:1;min-height:55vh;font:13px ui-monospace,monospace;tab-size:2}#ym{color:#B42318;background:#FDECEA;max-height:20vh;overflow:auto}#y button,#a .yb button{font:inherit;min-height:44px}g.edited>rect:first-of-type,g.edited>path:first-of-type{stroke-dasharray:none;filter:drop-shadow(0 0 3px #d55e00)}
body{font:16px system-ui,sans-serif;margin:0;color:#1B1F24;background:#fff;min-height:100vh;min-height:100dvh;display:flex;flex-direction:column}
main{flex:1 1 auto;min-width:0;display:flex;flex-direction:column}
#d{overflow:auto;padding:8px;flex:1 1 auto;background:#fff}#d[data-w=dark]{background:#14161b radial-gradient(circle,#2c313a 1px,transparent 1.3px) 0 0/24px 24px}#d[data-w=light]{background:#fff radial-gradient(circle,#d5dbe3 1px,transparent 1.3px) 0 0/24px 24px}#d svg{max-width:none;height:auto}#d svg>rect:first-of-type{fill:transparent!important}
#p{position:sticky;bottom:0;background:#F6F8FA;border-top:2px solid #8B949E;padding:12px 16px;min-height:3em;max-height:45vh;overflow:auto}#pm{position:fixed;left:50%;transform:translateX(-50%);z-index:6;min-height:36px;padding:4px 16px;border-radius:18px;background:#0B5CAD;color:#fff;border:2px solid #fff;font-weight:600;box-shadow:0 2px 10px #0006;cursor:pointer}#pm[hidden]{display:none}#pm:hover{background:#094A8C}@media print{#pm{display:none!important}}
#z{position:sticky;top:0;z-index:2;display:flex;flex-wrap:wrap;align-items:center;gap:8px;padding:6px 8px;background:#F6F8FA;border-bottom:1px solid #ccc}
#z button,#z select,#z input[type=search]{font:inherit;min-width:44px;min-height:44px}#z label{display:flex;align-items:center;gap:4px}#z input[type=checkbox]{width:22px;height:22px}
#z .grp{display:flex;flex-wrap:wrap;align-items:center;gap:8px;padding-right:8px;border-right:1px solid #ccc}#fn{font-size:14px;color:#555}
#t{position:fixed;z-index:5;max-width:320px;background:#1B1F24;color:#fff;padding:8px 10px;border-radius:6px;font-size:14px;pointer-events:none;box-shadow:0 2px 8px #0005}
pre{white-space:pre-wrap;background:#fff;border:1px solid #ccc;padding:8px}
.ptitle{font-size:18px;display:block}.meta,.row{display:flex;flex-wrap:wrap;align-items:center;gap:6px 8px;margin:6px 0}.rl{font-weight:700}
.chip{display:inline-block;border:1px solid #8B949E;border-radius:12px;padding:1px 8px;background:#fff;color:inherit;font:13px system-ui}button.chip{cursor:pointer;min-height:28px}.chip.gap{border-style:dotted;color:#B42318}
.links{margin:8px 0}.links b{display:block}#d svg>:is(rect,text,path,polygon,g:not([class])){pointer-events:none}.lh{fill:none;stroke:transparent;stroke-width:14;pointer-events:stroke;cursor:pointer}.edge.epin polyline:not(.lh){stroke-width:4.5}.gl{display:block;font-size:13px;color:#555;margin:2px 0}#t .gl{color:#C9D1D9}.glr{margin:6px 0}.detail,.part div,.att div{margin:8px 0;white-space:pre-line}#t div{white-space:pre-line}#t .th{font-size:15px;margin-bottom:4px}#t .tm{display:flex;flex-wrap:wrap;gap:4px 10px;font-size:13px;color:#C9D1D9;margin-bottom:6px}#t .td{margin:4px 0}#t .ta{font-size:13px;color:#C9D1D9;margin:4px 0}#t .tc{font-size:12px;color:#F2CC60;font-style:italic;margin:2px 0}#t .tg{border-top:1px solid #444;padding-top:4px;margin-top:6px;font-size:12px}#t .tf{border-top:1px solid #444;margin-top:6px;padding-top:4px;font-size:12px;color:#8FB8E8}.pclose{float:right;position:sticky;top:0;min-width:44px;min-height:44px;font-size:20px;margin-left:8px}
.part{margin:8px 0;padding:6px 8px;border-left:4px solid #8B949E}.part img{max-width:100%;display:block;margin:6px 0;border:1px solid #ccc}
.aimg{display:block;max-width:100%;max-height:220px;margin:6px 0;border:1px solid #AEB6BF;border-radius:6px;object-fit:contain;background:#fff}.atext{white-space:pre-wrap;overflow-wrap:anywhere;margin:6px 0;padding:6px 8px;border-left:3px solid #AEB6BF;background:rgba(127,127,127,.08);border-radius:4px}.atext.long{max-height:7.5em;overflow:hidden}.atts{margin:8px 0}.att{margin:4px 0}.att a{color:#0B5CAD}
.tag{display:inline-block;font:700 11px system-ui;border:1px solid #555;border-radius:3px;padding:1px 4px;background:#EEF2F6;color:#222}.note{font-style:italic;color:#555}
.node,.group,.tg,.cover{cursor:pointer}.group:focus,.tg:focus,.cover:focus{outline:3px solid #0072B2}.node:focus{outline:none}.node:focus-visible>title+:is(rect,path,polygon),.node:focus-visible>title+g :is(rect,path,polygon){stroke:#0072B2;stroke-width:2}.node:hover rect,.node:hover path{filter:brightness(.95)}
.node.pin>title+:is(rect,path,polygon),.node.pin>title+g :is(rect,path,polygon){stroke:#0072B2;stroke-width:2;filter:drop-shadow(0 0 2px #0072B266)}
.tg rect{fill:#fff;stroke:#6B7280}.tg text{font:700 14px system-ui;fill:#374151}.tg:hover rect{fill:#E5E7EB}
.cover rect{fill:#E5E7EB;stroke:#6B7280;stroke-width:1.5;stroke-dasharray:7 4}.cover text{font:700 12px system-ui;fill:#374151}.cover .hint{font-weight:400;fill:#6B7280}
.node,.edge,.trunk{transition:opacity .2s}.cover{animation:pop .2s ease-out}
#fzx{position:fixed;top:8px;right:8px;z-index:5;min-height:44px;min-width:44px;font:inherit;opacity:.85}#fzx:focus-visible,#fzx:hover{opacity:1}html.full #z,html.full #tbl{display:none}html.full #fzx{display:block}html.full #d{padding:0}#sq{max-width:9em}.sr{position:absolute;width:1px;height:1px;overflow:hidden;clip:rect(0 0 0 0);white-space:nowrap}#d{cursor:grab;-webkit-print-color-adjust:exact;print-color-adjust:exact}#d:focus-visible{outline:3px solid #0072B2;outline-offset:-3px}a:focus-visible,.lnk:focus-visible,summary:focus-visible{outline:3px solid #0072B2;outline-offset:2px}#tbl{overflow:auto;padding:8px 16px;flex:1 1 auto}#tbl table{border-collapse:collapse;margin:0 0 24px;width:100%}#tbl caption{font-weight:700;text-align:left;margin:8px 0}#tbl th,#tbl td{border:1px solid #AEB6BF;padding:4px 8px;text-align:left;vertical-align:top}#tbl th{background:#EEF2F6}#mp{position:fixed;right:12px;bottom:12px;border:1px solid #888;background:#fff;z-index:20;overflow:hidden;box-shadow:0 2px 8px #0004;cursor:pointer}#mp img{position:absolute;inset:0;width:100%;height:100%;object-fit:fill}#mp div{position:absolute;border:2px solid #0072B2;background:#0072B21f;pointer-events:none}svg.sq .node,svg.sq .edge,svg.sq .trunk,svg.sq .group{opacity:.15}svg.sq .sqk{opacity:1}svg.sq .sqh{opacity:1}
svg.dim .node,svg.dim .edge,svg.dim .trunk{opacity:.55}svg.dim .hit{opacity:1}svg.dim .boff:not(.lh){opacity:.4}svg.dim .group{opacity:.8}
svg.fl .node,svg.fl .edge,svg.fl .trunk{opacity:.1}svg.fl .keep{opacity:1}svg.fl.dim .hit{opacity:1}
svg.fh .node:not(.keep),svg.fh .edge:not(.keep),svg.fh .trunk:not(.keep){visibility:hidden}
svg.flow path.lgl:not([stroke-dasharray]){stroke-dasharray:9 6;animation:flow 1s linear infinite}
svg.flow .edge path.ln[stroke-dasharray],svg.flow .trunk g path[stroke-dasharray],svg.flow path.lgl[stroke-dasharray]{animation:flowdots 3s linear infinite}
.fx{display:none;pointer-events:none}svg.flow .fx{display:block;fill:none;stroke:#fff;stroke-opacity:.7;stroke-width:1.4;stroke-dasharray:3 12;animation:flow 1s linear infinite}svg.flow .hit .fx{animation-duration:.45s}
svg.flow .edge.hit path.ln,svg.flow .trunk.hit g path{stroke-width:3.5}
.node{animation:rise .45s ease-out backwards}.node.pin>title+:is(rect,path,polygon),.node.pin>title+g :is(rect,path,polygon){animation:pulse 1.6s ease-in-out infinite}
#p{animation:slide .2s ease-out}
@keyframes flowdots{to{stroke-dashoffset:-14}}@keyframes rise{from{opacity:0;transform:translateY(8px)}}
@keyframes pulse{50%{stroke-width:5}}@keyframes slide{from{transform:translateY(12px);opacity:0}}
@keyframes flow{to{stroke-dashoffset:-15}}@keyframes pop{from{opacity:0}to{opacity:1}}
@media (max-width:700px){#zm{display:inline-block}#z:not(.open)>:not(#zm):not(.grp:first-of-type){display:none}#z .grp{border-right:0}#z{padding:4px 6px}#z.open{max-height:60vh;overflow:auto}#p{max-height:55vh;padding:22px 12px 10px;border-radius:14px 14px 0 0;box-shadow:0 -4px 16px #0004;position:sticky}#p::before{content:'';position:absolute;top:8px;left:50%;width:44px;height:5px;margin-left:-22px;border-radius:3px;background:#8B949E}#p.min{max-height:64px;overflow:hidden}#d{padding:4px}.ptitle{font-size:17px}#t{display:none}}
/* embed (?embed=1): the compact toolbar (zoom + menu) at any width */
html.embed #zm{display:inline-block}html.embed #z:not(.open)>:not(#zm):not(.grp:first-of-type){display:none}html.embed #z .grp{border-right:0}html.embed #z{padding:4px 6px}html.embed #z.open{max-height:60vh;overflow:auto}
/* touch screens: 44 px targets for the toolbar, the panel and the dialogs */
@media (pointer:coarse){#z button,#z select,#z input:not([type=checkbox]),#p button,.mdl button,.mdl input:not([type=checkbox]),.mdl select{min-height:44px;min-width:44px}#z input[type=checkbox],.mdl input[type=checkbox]{width:22px;height:22px}#z label{padding:6px 2px}}
@media (min-width:701px){#zm{display:none}}
@media (hover:none){#t{display:none}}
@media (prefers-reduced-motion:reduce){svg.flow .fx,svg.flow .edge path.ln,svg.flow .trunk g path,svg.flow path.lgl,.node,.node.pin>title+:is(rect,path,polygon),.node.pin>title+g :is(rect,path,polygon),#p{animation:none!important}.cover{animation:none}.node,.edge,.trunk{transition:none}}
@media print{#z,#p,#t,#mp,#live,.sr{display:none!important}body{display:block;min-height:0;background:#fff!important;color:#000}main{display:block}#d{overflow:visible!important;padding:0;background-image:none!important}#d svg{width:100%!important;max-width:100%!important;height:auto!important}.node,#p{animation:none!important}#tbl{overflow:visible}@page{margin:8mm}}
@media (prefers-color-scheme:dark){#tbl th{background:#161b22}#tbl th,#tbl td{border-color:#4b5563}body{background:#0d1117;color:#e6edf3}#d{background:#14161b}#z{background:#161b22;border-color:#444}#p{background:#161b22;border-color:#555}.chip{background:#0d1117}pre{background:#0d1117;color:#e6edf3;border-color:#444}.note,#fn{color:#aab}.att a{color:#79b8ff}}
.mdl{position:fixed;inset:0;z-index:12;background:rgba(0,0,0,.45);display:flex;align-items:center;justify-content:center}.mdl .yb{color:#111;max-width:min(92vw,460px);width:100%;box-sizing:border-box;max-height:92vh;overflow:auto}.mdl label{display:block;margin:8px 0}.mdl label span{display:block;font-size:.85em;margin-bottom:2px}.mdl input,.mdl select,.mdl textarea{font:inherit;min-height:40px;width:100%;box-sizing:border-box}.mdl label.chk{display:flex;align-items:center;gap:8px}.mdl .chk input{width:auto;min-height:0}.mdl pre{color:#b42318;white-space:pre-wrap}.mdl .mt{margin:6px 0;white-space:pre-wrap}.mdl small{display:block;color:#555}.mdl button{color:#111;background:#f3f3f3;border:1px solid #888;border-radius:6px}.mdl .go{background:#0b5cad;color:#fff;border-color:#0b5cad}.mdl .danger{background:#b42318;color:#fff;border-color:#b42318}.mdl button{font:inherit;min-height:40px;padding:0 14px}.mdl .go,.mdl .danger{font-weight:600}";

/// The page's Content-Security-Policy (a `<meta>` as the first element of `<head>`, so it governs everything after it).
/// Nothing loads from outside: only the inline script (and `wasm-unsafe-eval` to compile the embedded module), inline
/// styles, `data:`/`blob:` pictures, and requests to the page's own origin (the `serve` edit server). `'unsafe-inline'`
/// is unavoidable in a one-file page; the gain is `default-src 'none'`.
pub const CSP: &str = "default-src 'none'; script-src 'unsafe-inline' 'wasm-unsafe-eval'; style-src 'unsafe-inline'; img-src data: blob:; connect-src 'self'; base-uri 'none'";

static WASM: std::sync::OnceLock<&'static [u8]> = std::sync::OnceLock::new();

/// The committed WebAssembly build of the layout engine (`crates/diagram/assets/diagram.wasm`, rebuilt by
/// `just wasm-build`), for [`set_wasm`]. Left out of the wasm build itself.
#[cfg(not(target_arch = "wasm32"))]
pub const ENGINE_WASM: &[u8] = include_bytes!("../assets/diagram.wasm");

/// Give the page generator the WebAssembly build of the bridge (`evocaslab-atlas-diagram-wasm`). Pages made afterwards embed it, so
/// folding a container re-lays the picture out in the browser. Without it the page keeps the in-place fold (hiding).
pub fn set_wasm(bytes: &'static [u8]) {
    // A second call keeps the first module: one process, one build.
    WASM.set(bytes).unwrap_or_default();
}

/// The module given to [`set_wasm`] as base64, if any.
#[must_use]
pub fn wasm_base64() -> Option<String> {
    WASM.get().filter(|b| !b.is_empty()).map(|b| base64(b))
}

/// FNV-1a over the bytes; the page recomputes it over the wasm answer to see that the embedded module is current.
#[must_use]
pub fn checksum(text: &str) -> String {
    let h = text.bytes().fold(2_166_136_261_u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16_777_619)
    });
    format!("{h:08x}")
}

/// What stands for a withheld attachment text in the embedded model: a text-only attachment must keep one.
const WITHHELD: &str = "not in the export";

/// The model the page embeds for its layout engine, without the contents the policy keeps out of the export.
fn exported(model: &Model, docs: Documents) -> Model {
    let mut out = model.clone();
    let redact = |list: &mut Vec<Attachment>, allowed: &dyn Fn(bool) -> bool| {
        for a in list.iter_mut().filter(|a| !allowed(a.export)) {
            if !a.text.is_empty() {
                WITHHELD.clone_into(&mut a.text);
            }
        }
    };
    redact(&mut out.attachments, &|e| docs.allows(true, e));
    for n in &mut out.nodes {
        let node_export = n.export;
        if !docs.allows(node_export, true) {
            n.example.clear();
        }
        redact(&mut n.attachments, &|e| docs.allows(node_export, e));
        for part in &mut n.parts {
            let part_export = part.export;
            if !docs.allows(node_export, part_export) {
                part.example.clear();
            }
            redact(&mut part.attachments, &|e| {
                docs.allows(node_export, part_export && e)
            });
        }
    }
    out
}

/// The `const WASM=…` part of the page, empty without a module.
fn wasm_consts(model: &Model, layout: &Layout, svg: &str, docs: Documents) -> String {
    let Some(bytes) = WASM.get().filter(|b| !b.is_empty()) else {
        return String::new();
    };
    let json = serde_json::to_string(&exported(model, docs))
        .unwrap_or_default()
        .replace('<', "\\u003c");
    let view = serde_json::Value::String(layout.view_id.clone())
        .to_string()
        .replace('<', "\\u003c");
    format!(
        "const WASM=\"{}\";const MODEL={json};const VIEW={view};const SVG_SUM=\"{}\";",
        base64(bytes),
        checksum(svg)
    )
}

/// Constants the page starts from: the orientation the render used and the layout warnings.
fn page_state_consts(layout: &Layout) -> String {
    let ori = match layout.orientation {
        crate::layout::Orientation::Bands => "bands",
        crate::layout::Orientation::Columns => "columns",
        crate::layout::Orientation::Layers => "layers",
        crate::layout::Orientation::ByGroup => "by-group",
    };
    let warn = serde_json::to_string(&layout.warnings)
        .unwrap_or_else(|_| "[]".to_owned())
        .replace('<', "\\u003c");
    format!("const ORI0=\"{ori}\";const WARN0={warn};")
}

/// The interactive page.
#[must_use]
pub fn page(model: &Model, layout: &Layout, svg: &str, docs: Documents) -> String {
    page_with(model, layout, svg, docs, None)
}

/// The interactive page; with a `server` token the page saves its edits and the YAML through `evocaslab-atlas-diagram serve`.
#[must_use]
pub fn page_with(
    model: &Model,
    layout: &Layout,
    svg: &str,
    docs: Documents,
    server: Option<&str>,
) -> String {
    let server = server.map_or_else(
        || "null".to_owned(),
        |t| serde_json::Value::String(t.to_owned()).to_string(),
    );
    let body = svg.trim_start();
    let sources: Vec<serde_json::Value> = layout
        .nodes
        .iter()
        .filter(|p| p.shape == crate::layout::Shape::Source)
        .map(|p| {
            let label = if p.id == UNKNOWN_ID {
                UNKNOWN_PAGE_LABEL.to_owned()
            } else {
                p.lines.join(" ")
            };
            json!({"id": p.id, "label": label})
        })
        .collect();
    let lineage = model.uses_lineage();
    let has_sources = !sources.is_empty();
    let ic = crate::icons::inline;
    let sources = serde_json::Value::Array(sources)
        .to_string()
        .replace('<', "\\u003c");
    // Pending edits carry document contents as typed, so a restricted export leaves them out.
    let ex = if docs != Documents::All || model.edits_json.trim().is_empty() {
        "{}".to_owned()
    } else {
        model.edits_json.replace('<', "\\u003c")
    };
    let src = serde_json::Value::String(edits_name(&model.source_name))
        .to_string()
        .replace('<', "\\u003c");
    format!(
        "<!doctype html><html lang=\"{lang}\"><head><meta http-equiv=\"Content-Security-Policy\" content=\"{CSP}\"><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n<title>{}</title><style>{STYLE}{STYLE_CONTROLS}{STYLE_A11Y}</style></head><body>\n<div id=\"z\" role=\"toolbar\" aria-label=\"Zoom, filters and containers\"><button type=\"button\" id=\"zm\" aria-expanded=\"false\" aria-controls=\"z\">☰ Menu</button><div class=\"grp\"><button type=\"button\" id=\"zo\" aria-label=\"Zoom out\">−</button><button type=\"button\" id=\"zf\" aria-label=\"Fit width\" title=\"Fit width (W)\">↔</button><button type=\"button\" id=\"za\" aria-label=\"Fit to screen\" title=\"Fit to screen (F)\">⤢</button><button type=\"button\" id=\"z1\" aria-label=\"Actual size\">1:1</button><button type=\"button\" id=\"zi\" aria-label=\"Zoom in\">+</button><button type=\"button\" id=\"th\" title=\"Theme: auto, light, dark\">{half} Auto</button><button type=\"button\" id=\"lg\" title=\"Language / Мова\">{globe} EN</button><button type=\"button\" id=\"wth\" title=\"Canvas theme: as the app, light, dark\">{canvas} {half} Auto</button><button type=\"button\" id=\"wlg\" aria-label=\"Canvas language: as the app\" title=\"Canvas language: as the app, UK, EN\">{canvas} {globe} =</button></div><div class=\"grp\"><label id=\"fdl\"{fdl}>Source <select id=\"fd\"><option value=\"\">all</option></select></label><label>Search <input type=\"search\" id=\"fq\" placeholder=\"name\"></label><label><input type=\"checkbox\" id=\"fx\"> hide the rest</label><button type=\"button\" id=\"fr\">Reset</button></div><div class=\"grp\"><button type=\"button\" id=\"fo\">Collapse all</button><button type=\"button\" id=\"f1\" title=\"Keep only the top level expanded, collapse the nested ones\">Top level</button><input type=\"search\" id=\"sq\" placeholder=\"Search (/)\" aria-label=\"Find an element\" size=\"12\"><button type=\"button\" id=\"sp\" aria-pressed=\"false\" title=\"Only the found boxes and their path from sources to consumers\">Path</button><button type=\"button\" id=\"xs\" title=\"Save the view as SVG\">SVG</button><button type=\"button\" id=\"xp\" title=\"Save the view as PNG\">PNG</button><select id=\"xk\" aria-label=\"PNG scale\" title=\"PNG scale\"><option value=\"1\">1×</option><option value=\"2\" selected>2×</option><option value=\"3\">3×</option></select><button type=\"button\" id=\"mm\" title=\"Minimap (M)\">Map</button><button type=\"button\" id=\"fz\" aria-pressed=\"false\" title=\"Full screen (Z)\">{expand} Full screen</button><button type=\"button\" id=\"ob\" hidden title=\"Layout: columns or bands\">Columns</button><button type=\"button\" id=\"wb\" hidden aria-label=\"Layout warnings\">⚠</button><button type=\"button\" id=\"tv\" aria-pressed=\"false\" title=\"Show the diagram as two tables\">Table</button><button type=\"button\" id=\"lk\" title=\"Copy a link to this view\">{link} Link</button><button type=\"button\" id=\"ud\" hidden aria-label=\"Undo the last YAML change\" title=\"Undo the last YAML change (Ctrl+Z)\">↶</button><button type=\"button\" id=\"rd\" hidden aria-label=\"Redo the last YAML change\" title=\"Redo (Ctrl+Y)\">↷</button><button type=\"button\" id=\"ff\"{ffh} aria-pressed=\"false\">{play} Flow</button><button type=\"button\" id=\"fg\" hidden title=\"The model's abbreviations and terms\">{book} Glossary</button><button type=\"button\" id=\"fa\" hidden>{clip} Attachments</button></div><div class=\"grp\"><button type=\"button\" id=\"fe\" aria-pressed=\"false\" title=\"Edit text, add files and links, fix lines\">✎ Edit</button><button type=\"button\" id=\"fu\" title=\"Discard edits that are not in the file yet\">↶ Discard</button><button type=\"button\" id=\"fv\" hidden title=\"Read the YAML and the files from disk again\">{refresh} Reload</button><button type=\"button\" id=\"fy\" hidden title=\"Edit the model YAML itself and redraw\">YAML</button><button type=\"button\" id=\"fad\" hidden title=\"Add a box, a source or a container to the YAML\">+ Add</button><button type=\"button\" id=\"fk\" hidden aria-pressed=\"false\" title=\"Click the start, then the end of a line\">{link} Connect</button><button type=\"button\" id=\"fs\" title=\"Download the edits file\">⬇ Download edits</button><span id=\"fm\" role=\"status\"></span></div><span id=\"fn\" role=\"status\" aria-live=\"polite\"></span><span id=\"live\" class=\"sr\" role=\"status\" aria-live=\"polite\"></span></div>\n<button type=\"button\" id=\"fzx\" hidden title=\"Exit full screen (Esc)\">⤡ Exit</button>\n<main><h1 class=\"sr\">{0}</h1>\n<div id=\"d\" tabindex=\"0\" role=\"region\" aria-label=\"Diagram\">{body}</div>\n<div id=\"tbl\" hidden></div></main>\n<div id=\"t\" role=\"tooltip\" hidden></div>\n<div id=\"p\"><b>Click a box</b>, to pin its whole path and see details, document parts, attachments and an example. Hover to light up the linked boxes. The «−» button in a container's corner collapses it. Arrow keys move between boxes. View: {}.</div>\n<button type=\"button\" id=\"pm\" hidden>↓ More below</button>
<script>const I={};const F={sources};const SERVER={server};const EX={ex};const SRC={src};const ICO={icons};{warn}{wasm}{INLINE_MD}{SCRIPT}{I18N}{SHARE}</script></body></html>\n",
        esc(&layout.title),
        esc(&layout.view),
        info_json(model, layout, docs),
        warn = page_state_consts(layout),
        wasm = wasm_consts(model, layout, svg, docs),
        icons = crate::icons::json(),
        fdl = if lineage && has_sources { "" } else { " hidden" },
        ffh = if lineage { "" } else { " hidden" },
        half = ic("half"),
        globe = ic("globe"),
        canvas = ic("canvas"),
        expand = ic("expand"),
        link = ic("link"),
        play = ic("play"),
        book = ic("book"),
        clip = ic("clip"),
        refresh = ic("refresh"),
        lang = lang_code(layout.lang),
    )
}

/// The `lang` attribute value of a model language.
const fn lang_code(lang: crate::model::Lang) -> &'static str {
    match lang {
        crate::model::Lang::Uk => "uk",
        crate::model::Lang::En => "en",
    }
}

fn edits_name(source: &str) -> String {
    let stem = source.rsplit_once('.').map_or(source, |(a, _)| a);
    format!(
        "{}.edits.json",
        if stem.is_empty() { "model" } else { stem }
    )
}

/// The print page: the SVG scaled to one landscape A3 sheet.
#[must_use]
pub fn print_page(layout: &Layout, svg: &str) -> String {
    format!(
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><title>{}</title><style>@page{{size:A3 landscape;margin:8mm}}html,body{{margin:0;background:#fff}}svg{{display:block;width:100%;height:auto;max-height:280mm}}</style></head><body>{}</body></html>\n",
        lang_code(layout.lang),
        esc(&layout.title),
        svg.trim_start()
    )
}
