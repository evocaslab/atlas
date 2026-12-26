/* Appended to the page script after the i18n pass: the share link (view state in the URL hash), the orientation switch,
   the table view and the copy-link button. The main script calls the function declarations below (hoisted), so they stay
   `function`s; everything the main script reads before this file runs is a `var`.
   Hash format: `#<panel id>~key=value&key=value` (both parts optional). Keys: z zoom, x y scroll, f folded containers,
   d source filter, q name filter, h hide the rest, s search, p path mode, o b=bands, th app theme, wt canvas theme,
   l language, wl canvas language, tb table view, mm minimap. Defaults are left out. */
var wasmState, hqInit, HP, Z_INIT = 1;
function hid() {
  const h = location.hash.slice(1), i = h.indexOf("~");
  try { return decodeURIComponent(i < 0 ? h : h.slice(0, i)); } catch (e) { return ""; }
}
function hparams() {
  const h = location.hash.slice(1), i = h.indexOf("~");
  return new URLSearchParams(i < 0 ? "" : h.slice(i + 1));
}
function hstate() {
  const p = new URLSearchParams(), d = $("d"), set = (k, v) => { if (v !== "" && v !== undefined && v !== null) p.set(k, v); };
  if (Math.abs(Z - Z_INIT) > 0.0005) set("z", +Z.toFixed(3));
  if (Math.round(d.scrollLeft)) set("x", Math.round(d.scrollLeft));
  if (Math.round(d.scrollTop)) set("y", Math.round(d.scrollTop));
  const f = WX ? FOLD : [...CL];
  if (f.length) set("f", f.join(","));
  set("d", $("fd").value);
  set("q", $("fq").value.trim());
  if ($("fx").checked) set("h", "1");
  set("s", $("sq").value);
  if ($("sp").getAttribute("aria-pressed") === "true") set("p", "1");
  if (ORI !== ORI0) set("o", ORI === "bands" ? "b" : ORI === "layers" ? "l" : "c");
  const th = window.appTheme.get(), wt = window.wTheme.get(), [l, wl] = window.atlasLang.get();
  if (th !== "auto") set("th", th);
  if (wt !== "light") set("wt", wt);
  if (l !== HQ_L0) set("l", l);
  if (wl !== "auto") set("wl", wl);
  if (TV) set("tb", "1");
  const mp = document.getElementById("mp");
  if (mp && !mp.hidden) set("mm", "1");
  return p;
}
const HQ_L0 = /^uk|^ru/i.test(navigator.language || "") ? "uk" : "en";
function hwrite() {
  if (!HREADY) return;
  clearTimeout(HT);
  const s = hstate().toString(), h = (HID ? encodeURIComponent(HID) : "") + (s ? "~" + s : "");
  try { history.replaceState(null, "", location.pathname + location.search + (h ? "#" + h : "")); } catch (e) { /* sandboxed frame */ }
}
function hsync() {
  if (!HREADY) return;
  clearTimeout(HT);
  HT = setTimeout(hwrite, 300);
}
document.addEventListener("click", hsync);
document.addEventListener("input", hsync);
$("d").addEventListener("scroll", hsync, { passive: true });

/* copy link */
$("lk").onclick = async () => {
  hwrite();
  const u = location.href;
  let ok = false;
  try {
    /* a denied or unanswered permission prompt must not leave the button silent */
    await Promise.race([navigator.clipboard.writeText(u), new Promise((_, no) => setTimeout(no, 1500))]);
    ok = true;
  } catch (e) { /* no permission, no secure context or timeout */ }
  if (!ok) {
    const t = document.createElement("textarea");
    t.value = u; t.setAttribute("readonly", ""); t.style.cssText = "position:fixed;opacity:0";
    document.body.append(t); t.select();
    try { ok = document.execCommand("copy"); } catch (e) { ok = false; }
    t.remove();
  }
  $("live").textContent = ok ? "Link copied" : "Could not copy the link";
};

/* orientation: columns, bands or layers, in turn (needs the wasm relayout) */
const ORIS = { columns: ["Columns", "Layout: columns"], bands: ["Bands", "Layout: bands"], layers: ["Layers", "Layout: layers"] };
function setOb() {
  $("ob").textContent = (ORIS[ORI] || ORIS.columns)[0];
  $("ob").setAttribute("aria-pressed", ORI !== "columns");
}
/* a plain box model has one layout: no switch */
if (I._model && I._model.oneLayout) $("ob").hidden = true;
$("ob").onclick = () => {
  const prev = ORI;
  ORI = ORI === "columns" ? "bands" : ORI === "bands" ? "layers" : "columns";
  if (!relayout()) { ORI = prev; return; }
  setOb();
  zoom(ORI === "bands" ? fitW() : fitAll());
  $("d").scrollTo(0, 0);
  $("live").textContent = (ORIS[ORI] || ORIS.columns)[1];
};

/* >>> layout warnings: the badge in the toolbar and the list in the panel */
var WARNS = [];
function setWarn(list) {
  WARNS = list || [];
  const b = $("wb");
  b.hidden = !WARNS.length;
  b.textContent = "⚠ " + WARNS.length;
  b.title = "Layout warnings: " + WARNS.length;
  b.setAttribute("aria-label", b.title);
  if (P.dataset.k === "_warn") { if (WARNS.length) showWarn(); else closePanel(); }
}
function showWarn() {
  P.classList.remove("min");
  P.textContent = "";
  P.dataset.k = "_warn";
  const x = el("button", "✕", "pclose");
  x.type = "button"; x.title = "Close (Esc)"; x.setAttribute("aria-label", "Close"); x.onclick = closePanel;
  P.append(x, el("b", "⚠ Layout warnings (" + WARNS.length + ")", "ptitle tr"));
  const ul = el("ul");
  WARNS.forEach(w => ul.append(el("li", w)));
  P.append(ul);
}
$("wb").onclick = () => { if (P.dataset.k === "_warn") closePanel(); else showWarn(); };
setWarn(typeof WARN0 === "undefined" ? [] : WARN0);
/* <<< layout warnings */

/* >>> table filter: the table lists what the canvas shows (fold, source filter, name filter, hide the rest) */
function tableShown(n) {
  if (n.style.display === "none") return false;
  return !V.classList.contains("fl") || n.classList.contains("keep");
}
["fd", "fq", "fx"].forEach(id => $(id).addEventListener("input", () => { if (TV) buildTable(); }));
$("fr").addEventListener("click", () => { if (TV) buildTable(); });
/* <<< table filter */

/* table view: the drawn boxes and lines as two plain tables */
function buildTable() {
  const box = $("tbl"), shown = tableShown;
  box.textContent = "";
  const table = (cap, heads, rows) => {
    const t = el("table"), th = el("thead"), hr = el("tr"), tb = el("tbody");
    t.append(el("caption", cap));
    heads.forEach(h => { const c = el("th", h); c.setAttribute("scope", "col"); hr.append(c); });
    th.append(hr);
    rows.forEach(r => {
      const tr = el("tr");
      r.forEach(v => { const td = el("td"); if (v instanceof Node) td.append(v); else td.textContent = v; tr.append(td); });
      tb.append(tr);
    });
    t.append(th, tb);
    return t;
  };
  const nodes = [...V.querySelectorAll("g.node")].filter(shown).map(n => {
    const id = n.dataset.id, i = I[id] || { label: id };
    const b = el("button", (i.icon ? i.icon + " " : "") + i.label, "lnk");
    b.type = "button";
    b.onclick = () => go(id);
    return [b, i.kind || "", (i.sources || []).map(s => s.label).join(", ")];
  });
  const name = id => (I[id] && I[id].label) || id;
  const lines = [...V.querySelectorAll("g.edge")].filter(shown).map(e => {
    const d = edgeInfo(e);
    return [name(e.dataset.from), name(e.dataset.to), d ? d.line : ""];
  });
  V.querySelectorAll("g.trunk").forEach(t => {
    if (!shown(t)) return;
    const lab = [...t.querySelectorAll("text")].map(x => x.textContent.trim()).filter(Boolean).join(" ");
    t.dataset.to.split(" ").forEach(to => { if (I[to] && to !== t.dataset.source) lines.push([name(t.dataset.source), name(to), lab]); });
  });
  box.append(
    table("Diagram boxes", ["Name", "Kind", "Sources"], nodes),
    table("Diagram lines", ["From", "To", "Line label"], lines)
  );
}
$("tv").onclick = () => {
  TV = !TV;
  $("tv").setAttribute("aria-pressed", TV);
  $("d").hidden = TV;
  $("tbl").hidden = !TV;
  if (TV) buildTable();
  $("live").textContent = TV ? "Shown as tables" : "Shown as a diagram";
  hsync();
};

/* restore from the hash: what needs no wasm now, folds and orientation once the wasm is known (wasmReady) */
function wasmReady(ok) {
  wasmState = ok;
  if (hqInit) hqFinish();
}
function hqFinish() {
  const g = k => HP.get(k), d = $("d");
  if (wasmState) {
    const ids = GINFO.map(x => x.id), f = (g("f") || "").split(",").filter(x => ids.includes(x));
    ORI = g("o") === "b" ? "bands" : g("o") === "l" ? "layers" : g("o") === "c" ? "columns" : ORI0;
    if (f.length || ORI !== ORI0) { FOLD = f; relayout(); $("fo").textContent = FOLD.length ? "Expand all" : "Collapse all"; }
    setOb();
  } else {
    const ids = GR.map(x => x.dataset.id);
    (g("f") || "").split(",").filter(x => ids.includes(x)).forEach(x => CL.add(x));
    if (CL.size) render();
  }
  if (g("x")) d.scrollLeft = +g("x") || 0;
  if (g("y")) d.scrollTop = +g("y") || 0;
  scrollTo(0, 0); /* the search jump may have scrolled the window itself; the toolbar stays in view */
  HREADY = true;
  hsync();
}
{
  HP = hparams();
  Z_INIT = Z;
  const g = k => HP.get(k);
  if (g("th")) window.appTheme.set(g("th"));
  if (g("wt")) window.wTheme.set(g("wt"));
  if (g("l") || g("wl")) window.atlasLang.set(g("l"), g("wl"));
  if (g("z") && +g("z") > 0) zoom(+g("z"));
  if (g("d") && [...$("fd").options].some(o => o.value === g("d"))) $("fd").value = g("d");
  if (g("q")) $("fq").value = g("q");
  if (g("h") === "1") $("fx").checked = true;
  if (g("d") || g("q") || g("h")) applyFilter();
  if (g("s")) {
    $("sq").value = g("s");
    if (g("p") === "1") $("sp").setAttribute("aria-pressed", "true");
    doSearch();
  }
  if (g("tb") === "1") $("tv").click();
  if (g("mm") === "1") $("mm").click();
  hqInit = true;
  if (wasmState !== undefined) hqFinish();
}
