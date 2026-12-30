(function () {
  var sc = document.currentScript;
  var svg = sc && sc.ownerSVGElement;
  if (!svg || svg.__atlas) return;
  svg.__atlas = 1;
  var all = function (sel) { return Array.prototype.slice.call(svg.querySelectorAll(sel)); };
  // Flow views mark their parts with atlas-* classes; C4 views draw g.node, g.edge and g.trunk. Both end up with the
  // same classes, so one set of rules and one script serve every view kind.
  var nodes = all(".atlas-node,g.node"), edges = all(".atlas-edge,g.edge,g.trunk"), labels = all(".atlas-label");
  svg.classList.add("atlas-i");
  if (svg.querySelector("g.node")) svg.classList.add("atlas-c4");
  var nid = function (n) { return n.getAttribute("data-atlas-id") || n.getAttribute("data-id"); };
  var efrom = function (e) { return e.getAttribute("data-from") || e.getAttribute("data-source"); };
  // A C4 trunk names all of its targets in one `data-to`, with spaces between.
  var etos = function (e) { return (e.getAttribute("data-to") || "").split(/\s+/).filter(Boolean); };
  var byId = {};
  nodes.forEach(function (n) {
    n.classList.add("atlas-node");
    n.setAttribute("aria-pressed", "false");
    byId[nid(n)] = n;
  });
  edges.forEach(function (e) {
    e.classList.add("atlas-edge");
    // A wide invisible copy of the line, so a thin line is easy to point at.
    var p = e.querySelector("path");
    if (p) {
      var h = p.cloneNode(false);
      ["class", "data-hops", "stroke-dasharray", "marker-end", "marker-start"].forEach(function (a) { h.removeAttribute(a); });
      h.setAttribute("class", "atlas-hit");
      h.setAttribute("fill", "none");
      h.setAttribute("stroke", "transparent");
      h.setAttribute("stroke-width", "14");
      p.parentNode.insertBefore(h, p);
    }
  });
  var reduce = window.matchMedia && matchMedia("(prefers-reduced-motion: reduce)").matches;
  var playing = false, level = -1, timer = 0, pin = null, hov = null, loop = false, moving = !reduce, speed = 1;
  var btn = svg.querySelector(".atlas-play");
  svg.classList.add("atlas-js");
  // Loop and speed are kept for the session (a private window may refuse the storage: then they are not kept).
  function load(k) { try { return sessionStorage.getItem("atlas." + k); } catch (e) { return null; } }
  function save(k, v) { try { sessionStorage.setItem("atlas." + k, String(v)); } catch (e) { return; } }
  if (!reduce) loop = load("loop") === "1";
  if (/^[012]$/.test(load("speed") || "")) speed = +load("speed");

  // A visible line under the picture: what to do, and while something is lit, what is traced. The viewBox grows by
  // one line; the words follow the language of the nearest `lang` (Ukrainian or English).
  var lang = ((svg.closest && svg.closest("[lang]")) || document.documentElement).getAttribute("lang") || "en";
  // `rates` are the speeds as the button shows them; `count` is the readout next to the slider.
  var say = /^uk/i.test(lang) ? {
    hint: "Наведіть або натисніть блок, щоб простежити шлях · Esc скидає",
    node: "{n}: {b} до нього (синій), {a} після нього (помаранчевий) · Esc скидає",
    line: "Лінія {n}: {b} до неї (синій), {a} після неї (помаранчевий) · Esc скидає",
    step: "Крок {k} з {m}: {t}", count: "Крок {k} з {m}",
    play: "Показати хід", pause: "Пауза", replay: "Ще раз", next: "Крок уперед", back: "Крок назад", reset: "На початок",
    loop: "Повтор", speed: "Швидкість", flow: "Рух ліній", clear: "Скинути все", on: "увімкнено", off: "вимкнено",
    rates: ["0,5×", "1×", "2×"], change: "натисніть, щоб змінити", space: "Пробіл",
    bar: "Керування діаграмою", jump: "Перейти до кроку", start: "Початок"
  } : {
    hint: "Hover or click a box to trace its path · Esc clears",
    node: "{n}: {b} before it (blue), {a} after it (orange) · Esc clears",
    line: "Line {n}: {b} before it (blue), {a} after it (orange) · Esc clears",
    step: "Step {k} of {m}: {t}", count: "Step {k} of {m}",
    play: "Show the flow", pause: "Pause", replay: "Replay", next: "Step forward", back: "Step back", reset: "Back to start",
    loop: "Loop", speed: "Speed", flow: "Moving lines", clear: "Clear all", on: "on", off: "off",
    rates: ["0.5×", "1×", "2×"], change: "click to change", space: "Space",
    bar: "Diagram controls", jump: "Jump to step", start: "Start"
  };
  // fs: the type size and bh: the button height, in picture units; base: the viewBox and height before the bar.
  var hint = null, bar = null, tip = null, ruler = null, fs = 13, bh = 30, vbs = null, base = null, y0 = 0;
  var said = say.hint, room = 0, lines = 0, built = 0;
  function mk(tag, attrs, parent) {
    var e = document.createElementNS(svg.namespaceURI, tag);
    for (var k in attrs) e.setAttribute(k, attrs[k]);
    if (parent) parent.appendChild(e);
    return e;
  }
  // The picture's own background rect, if it has one: it grows with the picture, so the hint stands on it.
  var bg = null, open = false;
  function paint() { if (bg) bg.setAttribute("height", String(vbs[1] + vbs[3])); }
  // Give the picture `dy` more units of height under it (a negative `dy` gives room back).
  function grow(dy) {
    var h = svg.getAttribute("height"), hn = parseFloat(h);
    if (hn > 0 && /^[\d.]+(px)?$/.test(h)) svg.setAttribute("height", String(Math.round(hn * (vbs[3] + dy) / vbs[3])));
    vbs[3] += dy;
    svg.setAttribute("viewBox", vbs.join(" "));
    paint();
  }
  (function () {
    var vb = (svg.getAttribute("viewBox") || "").split(/[ ,]+/).map(Number);
    if (vb.length !== 4 || vb.some(isNaN)) return;
    vbs = vb;
    bg = all("rect").filter(function (r) { return r.parentNode === svg && +r.getAttribute("width") === vb[2] && +r.getAttribute("height") === vb[3]; })[0];
    // The flow's own play button gives its row to the bar.
    if (btn) { grow(-40); btn.parentNode.removeChild(btn); btn = null; }
    base = { vb: vbs.slice(), h: svg.getAttribute("height") };
  })();
  // The type size for the width the picture has on screen: at least 12 px when a wide diagram is scaled down to a
  // phone, and never more than a sixteenth of the picture. Without a width on screen (hidden), it grows with the picture.
  function sizeFor() {
    var f = Math.max(13, Math.round(base.vb[2] / 85)), r = 0;
    try { r = svg.getBoundingClientRect().width; } catch (e) { r = 0; }
    if (r > 0) f = Math.min(Math.max(f, Math.ceil(12 * base.vb[2] / r)), Math.round(base.vb[2] / 16));
    return f;
  }
  // The width of `s` in the bar's type: measured when the picture is on screen, estimated otherwise.
  function measure(s) {
    var w = 0;
    ruler.textContent = s;
    try { w = ruler.getComputedTextLength(); } catch (e) { w = 0; }
    return w > 0 ? w : s.length * fs * 0.6;
  }
  // The hint under the bar, wrapped into lines as wide as the picture; the picture grows when the text needs more
  // lines than it has room for (it never shrinks back, so the page does not jump while the pointer moves).
  function setHint(s) {
    if (s === said && hint && hint.firstChild) return;
    said = s;
    if (!hint) return;
    var out = [], cur = "", lh = Math.round(fs * 1.35);
    s.split(" ").forEach(function (w) {
      var t = cur ? cur + " " + w : w;
      if (cur && measure(t) > room) { out.push(cur); cur = w; } else cur = t;
    });
    out.push(cur);
    if (out.length > lines) { grow((out.length - lines) * lh); lines = out.length; }
    while (hint.firstChild) hint.removeChild(hint.firstChild);
    out.forEach(function (l, i) { mk("tspan", { x: hint.getAttribute("x"), dy: String(i ? lh : 0) }, hint).textContent = l; });
  }
  function name(el) {
    var t = el.querySelector && el.querySelector("title");
    return (el.getAttribute("aria-label") || (t && t.textContent) || nid(el) || "").trim();
  }
  function tell(kind, who, before, after) {
    setHint(kind ? say[kind].replace("{n}", who).replace("{b}", before).replace("{a}", after) : say.hint);
  }
  function clear() {
    svg.classList.remove("atlas-dim", "atlas-pinned");
    all(".atlas-on,.atlas-seen,.atlas-path,.atlas-sel,.atlas-up,.atlas-down").forEach(function (e) { e.classList.remove("atlas-on", "atlas-seen", "atlas-path", "atlas-sel", "atlas-up", "atlas-down"); });
    tell(null);
  }
  function same(l, e) {
    var a = l.getAttribute("data-atlas-id"), b = e.getAttribute("data-atlas-id");
    if (a && b) return a === b;
    return l.getAttribute("data-from") === efrom(e) && etos(e).indexOf(l.getAttribute("data-to")) >= 0;
  }
  function onEdge(e, cls) {
    e.classList.add(cls);
    labels.forEach(function (l) { if (same(l, e)) l.classList.add(cls); });
  }
  // The boxes and lines reachable from box `id` along the arrows (dir 1) or against them (dir -1).
  function reach(id, dir) {
    var seen = {}, lines = [], todo = [id];
    seen[id] = 1;
    while (todo.length) {
      var i = todo.shift();
      edges.forEach(function (e) {
        var from = efrom(e), tos = etos(e);
        if (dir > 0 ? from !== i : tos.indexOf(i) < 0) return;
        if (lines.indexOf(e) < 0) lines.push(e);
        (dir > 0 ? tos : [from]).forEach(function (b) {
          if (!seen[b]) { seen[b] = 1; todo.push(b); }
        });
      });
    }
    return { ids: Object.keys(seen), lines: lines };
  }
  // `dir` is "atlas-down" for what comes after the lit box and "atlas-up" for what comes before it.
  function trace(ids, lines, cls, dir) {
    ids.forEach(function (i) { if (byId[i]) byId[i].classList.add(cls, dir); });
    lines.forEach(function (e) { onEdge(e, cls); e.classList.add(dir); });
  }
  // Light `el` (a box or a line): the box and the lines at it strongly, their neighbours next, and the rest of the
  // path in both directions fainter; a pinned selection shows the whole path at full strength.
  function light(el, pinned) {
    clear();
    if (!el) return;
    svg.classList.add("atlas-dim");
    if (pinned) svg.classList.add("atlas-pinned");
    if (el.classList.contains("atlas-node")) {
      var id = nid(el), down = reach(id, 1), up = reach(id, -1);
      trace(up.ids, up.lines, "atlas-path", "atlas-up");
      trace(down.ids, down.lines, "atlas-path", "atlas-down");
      tell("node", name(el), up.ids.length - 1, down.ids.length - 1);
      edges.forEach(function (e) {
        var f = efrom(e), tos = etos(e);
        if (f === id || tos.indexOf(id) >= 0) {
          onEdge(e, "atlas-on");
          (f === id ? tos : [f]).forEach(function (i) { if (byId[i]) byId[i].classList.add("atlas-seen"); });
        }
      });
      el.classList.add("atlas-on");
      if (pinned) el.classList.add("atlas-sel");
    } else {
      var f2 = efrom(el), tos2 = etos(el), before = reach(f2, -1), after = {};
      tos2.forEach(function (t) {
        var r = reach(t, 1);
        r.ids.forEach(function (i) { after[i] = 1; });
        trace(r.ids, r.lines, "atlas-path", "atlas-down");
      });
      trace(before.ids, before.lines, "atlas-path", "atlas-up");
      var label = function (i) { return byId[i] ? name(byId[i]) : i; };
      tell("line", label(f2) + " → " + tos2.map(label).join(", "), before.ids.length - 1, Object.keys(after).length - tos2.length);
      onEdge(el, "atlas-on");
      [f2].concat(tos2).forEach(function (i) { if (byId[i]) byId[i].classList.add("atlas-on"); });
    }
  }
  function refresh() {
    if (playing || level >= 0) return;
    nodes.forEach(function (n) { n.setAttribute("aria-pressed", n === pin ? "true" : "false"); });
    if (pin) light(pin, true);
    else light(hov, false);
  }
  function target(ev) {
    var t = ev.target;
    return t && t.closest ? t.closest(".atlas-node,.atlas-edge,.atlas-label") : null;
  }
  function pick(el) {
    if (el && el.classList.contains("atlas-label")) {
      return edges.filter(function (e) { return same(el, e); })[0] || null;
    }
    return el;
  }
  svg.addEventListener("mouseover", function (ev) { hov = pick(target(ev)); refresh(); });
  svg.addEventListener("mouseout", function () { hov = null; refresh(); });
  svg.addEventListener("focusin", function (ev) { hov = pick(target(ev)); refresh(); });
  svg.addEventListener("focusout", function () { hov = null; refresh(); });
  // A click pins the box or line under it (the path through it stays lit); the same one again, or the background,
  // lets go. Enter and Space do the same on a focused box.
  function toggle(el) {
    if (playing || level >= 0) { stop(); level = -1; words(); }
    pin = el && el !== pin ? el : null;
    refresh();
  }
  svg.addEventListener("click", function (ev) {
    if (ev.target.closest && ev.target.closest(".atlas-bar")) return;
    toggle(pick(target(ev)));
  });

  // Steps: breadth-first from the start boxes; each step lights the boxes it reaches and the arrows into them.
  var steps = (function () {
    var starts = nodes.filter(function (n) { return n.classList.contains("atlas-initial"); });
    if (!starts.length) {
      starts = nodes.filter(function (n) {
        var i = nid(n);
        return !edges.some(function (e) { return etos(e).indexOf(i) >= 0; });
      });
    }
    if (!starts.length && nodes.length) starts = [nodes[0]];
    var seen = {}, out = [{ n: starts, e: [] }];
    starts.forEach(function (n) { seen[nid(n)] = 1; });
    for (var k = 0; k < out.length; k++) {
      var next = [], arrows = [];
      out[k].n.forEach(function (n) {
        var i = nid(n);
        edges.forEach(function (e) {
          if (efrom(e) !== i) return;
          etos(e).forEach(function (t) {
            if (!byId[t]) return;
            if (!seen[t]) { seen[t] = 1; next.push(byId[t]); }
            if (next.indexOf(byId[t]) >= 0 && arrows.indexOf(e) < 0) arrows.push(e);
          });
        });
      });
      if (next.length) out.push({ n: next, e: arrows });
    }
    return out;
  })();

  function show(k) {
    clear();
    svg.classList.add("atlas-dim");
    for (var j = 0; j <= k; j++) {
      var cls = j === k ? "atlas-on" : "atlas-seen";
      steps[j].n.forEach(function (n) { n.classList.add(cls); });
      steps[j].e.forEach(function (e) { onEdge(e, cls); });
    }
  }
  // The three speeds are 0.5×, 1× and 2× of 900 ms a step.
  var last = steps.length - 1, MS = [1800, 900, 450], ctl = {};
  function stepText(k) {
    return steps[k].n.map(name).join(", ");
  }
  // Light step `k` and say which one it is; -1 is the start: nothing lit.
  function stepSay(k) { return say.step.replace("{k}", k + 1).replace("{m}", steps.length).replace("{t}", stepText(k)); }
  function go(k) {
    level = k;
    if (k < 0) { clear(); } else {
      show(k);
      setHint(stepSay(k));
    }
    words();
  }
  function stop() { clearTimeout(timer); timer = 0; playing = false; words(); }
  function tick() {
    timer = 0;
    if (!playing) return;
    if (level >= last) level = -1;
    go(level + 1);
    if (level >= last && !loop) { stop(); return; }
    // After the last step a loop waits a little longer, then starts again.
    timer = setTimeout(tick, level >= last ? MS[speed] * 2 : MS[speed]);
  }
  function play() {
    pin = null;
    if (playing) { stop(); return; }
    if (level >= last) level = -1;
    playing = true; words();
    tick();
  }
  function stepBy(d) {
    pin = null; stop();
    var k = level + d;
    go(k < -1 ? last : k > last ? -1 : k);
  }
  function reset() { pin = null; hov = null; stop(); go(-1); refresh(); }
  // Jump straight to step `k` (-1 is the start), from the slider.
  function jumpTo(k) {
    k = Math.max(-1, Math.min(last, k));
    if (k === level && !playing) return;
    pin = null; stop(); go(k); refresh();
  }
  function clearAll() { stop(); level = -1; pin = null; hov = null; clear(); refresh(); words(); }
  // Under reduced motion the main button steps by hand; nothing runs by itself.
  function main() { if (reduce) stepBy(1); else play(); }

  // The control bar: buttons drawn as SVG groups (an icon, and words where there is room), so a copied diagram keeps
  // them. Four groups with a thin line between them: playback (the main button first, filled and wider), the step
  // slider with its "step n of m" readout, the view toggles, and clear. Each control works with Tab, Enter and Space
  // and with the mouse, has a name in the page's language, a tooltip on hover and on focus that names its key, and
  // aria-keyshortcuts; the toggles say their state with aria-pressed.
  var ICON = {
    play: "M0,0l10,6l-10,6z", pause: "M0,0h3.5v12h-3.5zM6.5,0h3.5v12h-3.5z", next: "M7.5,0h2.5v12h-2.5zM0,0l7,6l-7,6z",
    back: "M0,0h2.5v12h-2.5zM10,0v12l-7,-6z", replay: "M2,7a4,4 0 1 0 1.2,-3.2M1,0.5v4h4", loop: "M1,6v-1a3,3 0 0 1 3,-3h6M8,0l2.5,2l-2.5,2M11,7v1a3,3 0 0 1 -3,3h-6M4,13l-2.5,-2l2.5,-2",
    flow: "M0,6h2M3.5,6h2M7,6h4.5M8.5,3l3,3l-3,3", clear: "M1,1l10,10M11,1l-10,10", reset: "M1,6a5,5 0 1 0 1.5,-3.5M1,0v4h4"
  };
  var STROKED = { replay: 1, loop: 1, flow: 1, clear: 1, reset: 1 };
  // The key each control answers to: as the tooltip writes it, and as aria-keyshortcuts names it.
  var KEYS = { main: [say.space, "Space"], back: ["←", "ArrowLeft"], next: ["→", "ArrowRight"], reset: ["Home", "Home"], clear: ["Esc", "Escape"], jump: ["← → Home End", ""] };
  var GROUPS = [["main", "back", "next", "reset"], ["jump", "count"], ["loop", "speed", "flow"], ["clear"]];
  function widest(list) { return list.reduce(function (a, s) { return Math.max(a, Math.ceil(measure(s))); }, 0); }
  // `name` is the accessible name. `o.label`: 0 an icon only, 1 words too where the row has room, 2 always words (no
  // icon); `o.widest` lists every text the button may show (the longest sets its width); `o.toggle` adds aria-pressed.
  function add(id, icon, name, fn, o) {
    o = o || {};
    var g = mk("g", { "class": "atlas-btn" + (id === "main" ? " atlas-main" : ""), role: "button", tabindex: "0", "aria-label": name, "data-ctl": id }, bar);
    if (o.toggle) g.setAttribute("aria-pressed", "false");
    if (KEYS[id]) g.setAttribute("aria-keyshortcuts", KEYS[id][1]);
    g.__r = mk("rect", { height: String(bh), rx: String(bh / 2) }, g);
    g.__ic = icon ? mk("path", { "class": STROKED[icon] ? "s" : "f", d: ICON[icon] }, g) : null;
    g.__t = mk("text", { y: String(Math.round(bh / 2 + fs * 0.35)), "font-size": String(fs) }, g);
    g.__t.textContent = name;
    g.__icon = icon; g.__label = o.label || 0; g.__tw = widest(o.widest || [name]);
    g.addEventListener("click", function (ev) { ev.stopPropagation(); fn(); });
    g.addEventListener("keydown", function (ev) {
      if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); ev.stopPropagation(); fn(); }
    });
    hover(g);
    ctl[id] = g;
  }
  // Size button `g` as an icon or with its words (`words`: 2 on every button that has them, 1 on the main one only,
  // 0 on none); returns its width.
  function fit(g, words) {
    var pad = Math.round(bh * 0.42), iw = Math.round(bh * 0.5);
    var wide = g.__label === 2 || (g.__label === 1 && (words === 2 || (words === 1 && g.__main)));
    var tx = g.__ic ? pad + iw + Math.round(fs * 0.5) : pad;
    var w = wide ? Math.max(bh, tx + g.__tw + pad) : g.__main ? Math.round(bh * 1.6) : bh;
    if (g.__ic) g.__ic.setAttribute("transform", "translate(" + (wide ? pad : Math.round((w - iw) / 2)) + "," + Math.round((bh - iw) / 2) + ") scale(" + iw / 12 + ")");
    g.__t.setAttribute("x", String(tx));
    if (wide) g.__t.removeAttribute("display"); else g.__t.setAttribute("display", "none");
    g.__r.setAttribute("width", String(w));
    g.__w = w;
    return w;
  }
  function hover(g) {
    g.addEventListener("pointerenter", function () { showTip(g); });
    g.addEventListener("pointerleave", hideTip);
    g.addEventListener("focus", function () { showTip(g); });
    g.addEventListener("blur", hideTip);
  }
  function tipText(id) {
    var g = ctl[id], n = g.getAttribute("aria-label"), k = KEYS[id];
    if (g.hasAttribute("aria-pressed")) n += ": " + (g.getAttribute("aria-pressed") === "true" ? say.on : say.off);
    if (id === "speed") n += " · " + say.change;
    return k ? n + " (" + k[0] + ")" : n;
  }
  // The tooltip: above the control, inside the picture's width, gone on leave, blur and Esc.
  function showTip(g) {
    if (!tip) return;
    var s = tipText(g.getAttribute("data-ctl")), h = Math.round(fs * 1.9), w = Math.ceil(measure(s)) + fs;
    var x = Math.max(vbs[0] + 2, Math.min(vbs[0] + 12 + g.__x + g.__w / 2 - w / 2, vbs[0] + vbs[2] - w - 2));
    tip.__for = g;
    tip.firstChild.setAttribute("width", String(w));
    tip.firstChild.setAttribute("height", String(h));
    tip.lastChild.textContent = s;
    tip.lastChild.setAttribute("y", String(Math.round(h / 2 + fs * 0.35)));
    tip.setAttribute("transform", "translate(" + Math.round(x) + "," + Math.max(vbs[1], y0 + g.__y - h - 6) + ")");
    tip.removeAttribute("display");
  }
  function hideTip() { if (tip) { tip.setAttribute("display", "none"); tip.__for = null; } }
  // Jump to a step: a slider (role "slider"), a dot per position, 0 the start and 1..m the steps. The arrows, Home,
  // End, Page Up and Page Down move it, Space plays or pauses; a click or a drag on it scrubs.
  function slider(w) {
    var n = steps.length, x0 = bh / 2, x1 = w - bh / 2, y = String(bh / 2);
    var g = mk("g", { "class": "atlas-btn atlas-jump", role: "slider", tabindex: "0", "aria-label": say.jump, "aria-valuemin": "0", "aria-valuemax": String(n), "data-ctl": "jump" }, bar);
    mk("rect", { width: String(w), height: String(bh), rx: String(bh / 2) }, g);
    mk("path", { "class": "s", d: "M" + x0 + "," + y + "H" + x1 }, g);
    var pos = function (k) { return String(Math.round(x0 + (x1 - x0) * (k + 1) / n)); };
    for (var k = -1; k < n; k++) mk("circle", { "class": "atlas-tick", cx: pos(k), cy: y, r: String(Math.max(1.5, fs * 0.15)) }, g);
    g.__th = mk("circle", { "class": "atlas-thumb", cy: y, r: String(Math.round(bh * 0.3)) }, g);
    g.__pos = pos; g.__fixed = w; g.__w = w;
    var drag = false;
    function at(ev) {
      var m = g.getScreenCTM && g.getScreenCTM();
      if (!m) return;
      var p = svg.createSVGPoint();
      p.x = ev.clientX; p.y = ev.clientY;
      jumpTo(Math.round((p.matrixTransform(m.inverse()).x - x0) / (x1 - x0) * n) - 1);
    }
    g.addEventListener("pointerdown", function (ev) { drag = true; try { g.setPointerCapture(ev.pointerId); } catch (e) { drag = true; } at(ev); });
    g.addEventListener("pointermove", function (ev) { if (drag) at(ev); });
    g.addEventListener("pointerup", function () { drag = false; });
    g.addEventListener("pointercancel", function () { drag = false; });
    g.addEventListener("click", function (ev) { ev.stopPropagation(); });
    g.addEventListener("keydown", function (ev) {
      if (ev.key === " ") { ev.preventDefault(); ev.stopPropagation(); main(); return; }
      var d = { ArrowRight: 1, ArrowUp: 1, ArrowLeft: -1, ArrowDown: -1, PageUp: 3, PageDown: -3 }[ev.key];
      var to = ev.key === "Home" ? -1 : ev.key === "End" ? last : d ? level + d : null;
      if (to === null) return;
      ev.preventDefault(); ev.stopPropagation(); jumpTo(to);
    });
    hover(g);
    ctl.jump = g;
  }
  function relabel(id, icon, name, show) {
    var g = ctl[id];
    if (g.__t.textContent !== show) g.__t.textContent = show;
    g.setAttribute("aria-label", name);
    if (icon && g.__icon !== icon) { g.__icon = icon; g.__ic.setAttribute("d", ICON[icon]); g.__ic.setAttribute("class", STROKED[icon] ? "s" : "f"); }
  }
  function count(k) { return say.count.replace("{k}", k).replace("{m}", steps.length); }
  function words() {
    if (!bar || !open) return;
    // The main button changes its name and icon (play, pause, replay); it has no aria-pressed, as the name says it.
    var key = reduce ? "next" : playing ? "pause" : level >= last && level >= 0 ? "replay" : "play";
    relabel("main", key, say[key], say[key]);
    ctl.loop.setAttribute("aria-pressed", loop ? "true" : "false");
    ctl.flow.setAttribute("aria-pressed", moving ? "true" : "false");
    relabel("speed", null, say.speed + " " + say.rates[speed], say.rates[speed]);
    svg.classList.toggle("atlas-go", moving);
    ctl.back.classList.toggle("atlas-off", level < 0);
    ctl.reset.classList.toggle("atlas-off", level < 0 && !playing);
    var j = ctl.jump;
    j.__th.setAttribute("cx", j.__pos(level));
    j.setAttribute("aria-valuenow", String(level + 1));
    j.setAttribute("aria-valuetext", level < 0 ? say.start : stepSay(level));
    ctl.count.__t.textContent = count(level + 1);
    if (tip && tip.__for) showTip(tip.__for);
  }
  // Until the reader asks for them, the controls are one button. It opens the bar, starts, and keeps the focus.
  function expand() { open = true; build(); main(); ctl.main.focus(); }
  function controls() {
    add("main", "play", say.play, open ? main : expand, { label: 1, widest: open ? [say.play, say.pause, say.replay, say.next] : [say.play] });
    // Its words are semibold: a tenth more room than the ruler measures.
    ctl.main.__main = 1; ctl.main.__tw = Math.ceil(ctl.main.__tw * 1.1);
    if (!open) { ctl.main.setAttribute("aria-expanded", "false"); return; }
    add("back", "back", say.back, function () { stepBy(-1); });
    if (!reduce) add("next", "next", say.next, function () { stepBy(1); });
    add("reset", "reset", say.reset, reset);
    // The slider takes up to a width that grows with the number of steps; the readout beside it is as wide as its
    // longest text.
    var cw = widest([count(steps.length)]), gap = Math.round(fs * 0.45);
    var want = Math.round(Math.min(fs * 14, Math.max(fs * 6, steps.length * fs * 1.2)) + bh);
    slider(Math.max(bh * 3, Math.min(want, room - cw - gap)));
    var c = mk("g", { "class": "atlas-count", "aria-hidden": "true", "data-ctl": "count" }, bar);
    c.__t = mk("text", { y: String(Math.round(bh / 2 + fs * 0.35)), "font-size": String(fs) }, c);
    c.__fixed = cw; c.__w = cw;
    ctl.count = c;
    add("loop", "loop", say.loop, reduce ? function () { return; } : function () { loop = !loop; save("loop", loop ? 1 : 0); words(); }, { toggle: 1, label: 1 });
    if (reduce) ctl.loop.setAttribute("aria-disabled", "true");
    add("speed", null, say.speed, function () { speed = (speed + 1) % 3; save("speed", speed); words(); }, { label: 2, widest: say.rates });
    add("flow", "flow", say.flow, function () { moving = !moving; words(); }, { toggle: 1, label: 1 });
    add("clear", "clear", say.clear, clearAll);
  }
  // Place the groups in rows as wide as the picture, a new row when a group does not fit; `apply` moves the controls
  // and draws the lines between groups. Returns the rows and their height.
  function layout(words, apply) {
    var gap = Math.round(fs * 0.45), split = Math.round(fs * 1.4), rg = Math.round(fs * 0.6), x = 0, row = 0, seps = [];
    GROUPS.forEach(function (ids) {
      ids = ids.filter(function (i) { return ctl[i]; });
      if (!ids.length) return;
      var ws = ids.map(function (i) { return ctl[i].__fixed || fit(ctl[i], words); });
      var gw = ws.reduce(function (a, b) { return a + b; }, 0) + gap * (ws.length - 1);
      if (x > 0 && x + split + gw > room) { row++; x = 0; } else if (x > 0) { seps.push([x + split / 2, row]); x += split; }
      ids.forEach(function (i, k) {
        var g = ctl[i];
        if (apply) { g.__x = x; g.__y = row * (bh + rg); g.setAttribute("transform", "translate(" + x + "," + g.__y + ")"); }
        x += ws[k] + gap;
      });
      x -= gap;
    });
    if (apply) {
      seps.forEach(function (s) { mk("path", { "class": "atlas-sep", d: "M" + s[0] + "," + (s[1] * (bh + rg) + Math.round(bh * 0.2)) + "v" + Math.round(bh * 0.6) }, bar); });
    }
    return { rows: row + 1, h: (row + 1) * bh + row * rg };
  }
  // Draw the bar, the hint and the tooltip for the width the picture has now (again when that width changes a lot).
  function build() {
    [bar, hint, tip, ruler].forEach(function (e) { if (e && e.parentNode) e.parentNode.removeChild(e); });
    vbs = base.vb.slice();
    if (base.h === null) svg.removeAttribute("height"); else svg.setAttribute("height", base.h);
    svg.setAttribute("viewBox", vbs.join(" "));
    paint();
    fs = built = sizeFor(); bh = Math.round(fs * 2.3); room = vbs[2] - 24; ctl = {}; hint = null;
    y0 = vbs[1] + vbs[3] + 4;
    ruler = mk("text", { "font-size": String(fs), visibility: "hidden", "aria-hidden": "true" }, svg);
    bar = mk("g", { "class": "atlas-bar", role: "group", "aria-label": say.bar, transform: "translate(" + (vbs[0] + 12) + "," + y0 + ")" }, svg);
    // In the bar, the arrows step, Home goes to the start and End to the last step (the slider handles its own keys).
    bar.addEventListener("keydown", function (ev) {
      if (!open || ev.ctrlKey || ev.altKey || ev.metaKey) return;
      var f = { ArrowLeft: function () { stepBy(-1); }, ArrowRight: function () { stepBy(1); }, Home: reset, End: function () { jumpTo(last); } }[ev.key];
      if (!f) return;
      ev.preventDefault(); ev.stopPropagation(); f();
    });
    controls();
    // Words on the buttons as far as they cost no extra row: on all of them, else on the main one, else icons only.
    var least = layout(0, false).rows, wide = [2, 1, 0].filter(function (k) { return layout(k, false).rows <= least; })[0];
    var res = layout(wide, true), lh = Math.round(fs * 1.35);
    // Room for two lines of hint; setHint grows it when a text needs more.
    grow(4 + res.h + Math.round(fs * 2) + lh);
    lines = 2;
    hint = mk("text", { "class": "atlas-hint", x: String(vbs[0] + 12), y: String(y0 + res.h + Math.round(fs * 1.3)), "font-size": String(fs), "aria-live": "polite" }, svg);
    tip = mk("g", { "class": "atlas-tip", "aria-hidden": "true", display: "none" }, svg);
    mk("rect", { rx: String(Math.round(fs * 0.4)) }, tip);
    mk("text", { x: String(Math.round(fs / 2)), "font-size": String(fs) }, tip);
    words();
    var s = said;
    said = null;
    setHint(s);
  }
  if (base) {
    build();
    // A picture hidden at load (a closed tab, the other language) or resized to a phone gets its bar drawn again.
    if (window.ResizeObserver) new ResizeObserver(function () { if (Math.abs(sizeFor() - built) > 1) build(); }).observe(svg);
  }

  // Keyboard: Enter or Space pins the focused box, Escape lets go; the arrows walk the graph (right along an arrow,
  // left against it, up and down through the boxes in reading order) and carry the pin with them.
  function walk(from, key) {
    var id = nid(from), i = nodes.indexOf(from);
    if (key === "ArrowUp" || key === "ArrowDown") return nodes[i + (key === "ArrowDown" ? 1 : -1)] || null;
    var out = key === "ArrowRight";
    if (!out && key !== "ArrowLeft") return null;
    var other = function (e) {
      if (!out) return etos(e).indexOf(id) >= 0 ? efrom(e) : null;
      return efrom(e) === id ? etos(e).filter(function (t) { return byId[t]; })[0] : null;
    };
    var hit = edges.filter(function (e) { return byId[other(e)]; })[0];
    return hit ? byId[other(hit)] : null;
  }
  svg.addEventListener("keydown", function (ev) {
    var el = ev.target && ev.target.classList && ev.target.classList.contains("atlas-node") ? ev.target : null;
    if (ev.key === "Escape") { hideTip(); clearAll(); return; }
    if (!el) return;
    if (ev.key === "Enter" || ev.key === " ") { ev.preventDefault(); toggle(el); return; }
    if (ev.key.indexOf("Arrow") === 0) {
      var next = walk(el, ev.key);
      if (next) { ev.preventDefault(); if (pin) pin = next; next.focus(); refresh(); }
    }
  });
})();
