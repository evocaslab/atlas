# evocaslab-atlas-diagram

A thin, deterministic diagram renderer for information models, part of
[evocaslab-atlas](../../README.md).

```bash
evocaslab-atlas-diagram validate model.yaml
evocaslab-atlas-diagram views model.yaml
evocaslab-atlas-diagram render model.yaml --view operators --format svg  -o out.svg
evocaslab-atlas-diagram render model.yaml --format html -o out.html   # one file, inline SVG, hover tooltip and highlight, click panel, no external requests
evocaslab-atlas-diagram render model.yaml --format html --documents marked -o out.html   # skip content marked `export: false`
evocaslab-atlas-diagram diff old.yaml new.yaml --format svg -o diff.svg   # added / removed / changed marked; --format text lists them, exit 1 when different
evocaslab-atlas-diagram render model.yaml --format pdf  -o out.pdf    # A3 landscape through headless Chrome (`--chrome`)
```

Model (strict YAML 1.2 subset, see `tests/fixtures/model.diagram.yaml`): `nodes` (`kind` source / document / datum / program / operation, `role` collector / output / consumer, `when`, `views`), `edges`. A source is a node with `kind: source` and a `color` (`#RRGGBB` or `auto`), no column and no
`sources:`; other nodes name it in `sources: [<id>]`. A `divisions:` section is refused.

**`color: auto`.** A source may leave its colour to the renderer:

```yaml
nodes:
  - {id: loans, kind: source, label: "Loans", color: "#3763AD"}  # written: never changes
  - {id: returns, kind: source, label: "Returns", color: auto}   # chosen
```

The colour comes from eight in a fixed order (`PALETTE` in `src/layout/auto.rs`; each keeps 3:1 contrast on the light
and the dark page). Sources whose lines meet, in any view, orientation or density of the whole model, get colours that
do not look alike; written colours stay as they are, and the same model always gives the same choice. The choice is
made when the model is read, so the page and its wasm build draw the same colours. A source without `color` is still
refused. Limits: only six of the eight stay apart under every vision, so many sources that all meet can still get the
warning below; adding a source or a line may move other `auto` colours; a `--hide` or `--fold` picture is not analysed
again. To pin the choice, write it into the model:

```bash
evocaslab-atlas-diagram validate --write-colours model.yaml   # prints  returns: "#RRGGBB"
```

`validate` and `render` print one line per pair of sources whose lines cross or run side by side in colours that look
alike (`OKLab` distance under 0.10, for normal vision or simulated protanopia, deuteranopia or tritanopia; the line
names the closest one). It is a `warning:`, or a `note:` when only a colour-vision deficiency confuses the two, since
their marker shapes differ. Neither changes the exit code (`src/layout/clash.rs`, `src/colour.rs`).

- **Diff between two models:** `evocaslab-atlas-diagram diff old.yaml new.yaml [--view V] --format text|svg|html [-o FILE]`, or `evocaslab-atlas-diagram diff --git-rev REV model.yaml` (the old side is the file as of that git revision, the new side the working file). Boxes (sources too) match by id, lines by `from>to`; a box is *changed* when any field differs (label, kind, role, sources, group, icon, detail, views, tags, parts, ...), a line when its label, `covered`, `style` or `width` differs (`src/diff.rs`). The picture is the new model with the removed boxes and lines of the old one merged back (with the containers they sat in), marked so it reads without colour: added = green outline and a «+» badge, removed = red dashed outline, strikethrough on the label (dashed line for a line) and a «−» badge, changed = amber outline and a «~» badge; lines also get a coloured halo and a badge on their longest run; a legend of the three marks sits at the top right. `text` (the default) prints one line per change (`+ node id "label"`, `- edge a>b`, `~ node id: field old -> new; ...`) and exits 0 when the models are equal, 1 when they differ; `svg` and `html` exit 0. The change list covers the whole model, the picture only the chosen `--view`. `diff` takes `--orientation columns|bands`, and `--hide` and `--fold` as `render` does, applied to both sides (a token only one side knows applies to that side). In `serve` the page has a «⇄ Compare» button with a revision field (default `HEAD`): it asks `GET /diff?rev=REV` (JSON: `svg`, `text`, `count`) and (files beside the model, such as examples, are read from the working tree on both sides) shows the marked picture in the canvas with the change list in the panel; «Back» restores the normal view without a reload. Marks are an optional `mark` on `PlacedNode`/`PlacedEdge` (none by default, so ordinary output and the golden are byte-identical).
- **Box shapes per kind:** an optional top-level `kinds:` map (`document`, `datum`, `program`, `operation`, `source`) sets `shape: rect|rounded|component|artifact|database|note|actor` and `stereotype: true` («document» in small text above the title). Icons sit at the top right and the box size is unchanged, so the layout does not move; the legend draws the same shapes; a kind may also set `line_style` and `line_width` as defaults for lines leaving boxes of that kind (an edge's own value wins); `serve` can patch all four keys (`kind_set`). Without `kinds:` the picture is byte for byte as before.
- **Legend caption per kind:** a kind may set `legend: {uk: "Група таблиць", en: "Table group"}` (one language alone serves both; a blank one is ignored), shown in the key and in each box's description instead of the built-in caption; YAML only (not a `kind_set` key). The built-in caption of `source` is the neutral "Source" ("Джерело") in a lineage model (`Model::uses_lineage`: a source, `sources:` or `unknown: true`), and the generic "Group" in a structure or database model; a model whose sources are divisions says so with `source: {legend: {uk: "Підрозділ або джерело", en: "Division or source"}}`. The five kinds stay fixed: they carry layout and validation rules (columns, the source rule), so a model renames a kind with `legend:` and reshapes it with `shape:` instead of adding a kind, for example a database view: `datum: {shape: database, legend: {uk: "Таблиця", en: "Table"}}`.
- **Entity and class boxes:** a node may set `members: ["id: INTEGER PK", ...]`, one text per row: the box gets a separator under the title and the rows below it (11 px, cut with an ellipsis when wider than the box; the click panel lists them too), and grows by 14 px per row. An edge may set `from_card` and `to_card`, short texts (`1`, `0..1`, `0..*`) written at the line's start and end, above the line (all three layouts; the head is still the edge's `arrow:`, `none` for a plain association). A database schema written in this shape (one node per table, `members` for the columns, one edge per foreign key; example: `tests/fixtures/schema.diagram.yaml`) draws with `evocaslab-atlas-diagram render schema.diagram.yaml` (or `--orientation layers`). Not yet: an operations compartment, visibility marks, inheritance heads, sequence and state kinds (Mermaid stays the tool for those). A model without `members` and cardinalities renders byte for byte as before. An edge's `kind` is a word the key shows beside a sample of the edge's `color` and `style`.
- **PlantUML export:** `--format puml` writes the model as PlantUML text (`render model.yaml --format puml -o out.puml`; respects `--view`, `--hide`, `--fold`): sources are `actor`s coloured like their line, documents `artifact`, data `database`, programs and operations `component`, containers nested `package`, lines `-->` with the label; a line's `style: dashed|dotted` becomes `-[dashed]->` / `-[dotted]->` (uncovered lines are dotted) and `width` becomes `thickness=N`; `kinds:` shapes map to `rectangle|component|artifact|database|note|actor` plus a `<<kind>>` stereotype; an edge's `arrow` ends the line with `>` (filled), nothing (`none`), `>>` (`open`) or `*` (`diamond`). Deterministic.
- **Containers and icons:** `groups: [{id, label, icon, detail}]` and `group: <id>` on a node draw a dashed, labelled
  frame around neighbouring boxes of one column (members move together, at the first member's place). `icon:` (an emoji
  or a short symbol) works on sources, nodes and groups. A group's optional `color: "#RRGGBB"` tints its frame and
  header, gives the program and operation boxes inside a coloured border and fill, and colours the lines that leave
  boxes without a source (a source's colour still wins).
- **Document parts:** `parts: [{name, format, detail, example | example_file, images, export}]` on a node, `format` is
  `word`, `excel`, `google_doc`, `google_sheet`, `google_slides` (tags GDoc, GSheet, GSlides), `powerpoint`, `pdf`, `text`, `text_images`, `image` or `other`; each shows as a tag (W, X, PPT, PDF, TXT, TXT+IMG) on
  the box and as a block in the click panel (the format name is not repeated when the tag already says it) with its text and pictures (`png`, `jpg`, `gif`, `webp`, `svg`, embedded as
  data URIs). `export: false` (on a part or a node) keeps the content out of `--documents marked`; `--documents none`
  keeps only names, formats and descriptions; `all` (default) keeps everything.
- **Nested containers:** `groups[].parent` nests a container in another; a division's `group:` puts its source box in
  a container, an operation (`kind: operation`, `role: consumer`, a hexagon) sits in the fourth column «Споживачі»,
  also inside containers. Edges may skip a column (collector to consumer); they cross it below the boxes.
- **Attachments (how to add files):** `attachments: [{name, file | url, detail, export}]` on the model, a node or a
  part. `file` (relative to the YAML, at most 4 MB) is embedded as a data URI and downloads from the panel; `url`
  (http or https) is a link, always shown. Exactly one of the two. `--documents all|marked|none` and `export: false`
  decide which files are embedded.
- **Interactive extras:** a toolbar with filters (source division, name search, only what the bot does not cover, hide
  the rest), a "−" toggle on every container (fold in place; the layout is not recomputed), pinning a box by click
  to highlight its whole upstream and downstream chain, and animated flow along the lines, **on by default** (solid lines move, dotted ones drift slowly and stay dotted, the lines of a hovered chain speed up; boxes rise in on load, a pinned box pulses, the panel slides up; «Потік» pauses it; a model without lineage hides the toggle, the «Джерело» filter and the kind and role chips; everything is off under
  `prefers-reduced-motion`).
- **Interactive page:** hovering or focusing a box dims everything not connected to it; a tooltip shows label, time,
  start of the description and the format tags; clicking a box or a container opens the panel (`#id` deep links work).
- **Lines:** a line has a wide invisible hit area. Hovering one dims the rest, lights its two boxes and shows «A → B» and the label; clicking opens a line panel (both ends as buttons, label, coverage; in edit mode the label, «covered» and «✕ лінія»). Hovering or clicking a source trunk acts like its source box.
- **Fit:** «↔» (key W) fits the width, «⤢» (key F) fits the whole picture on the screen, «1:1» (0) is true size, «−»/«+» zoom, Ctrl+wheel zooms; on a phone the page opens fitted to the width.
- **Phone:** under 700 px wide the toolbar shows only the zoom buttons and «☰ Меню» (the rest opens on tap, scrolls inside), the panel is a bottom sheet, the hover tooltip is off on touch screens (a tap opens the panel), the panel does not open by itself on load, and pinch zoom works.
- **Attachments are visible:** a box with files or links (its own or its parts') carries a paperclip «N» chip at the bottom right and the tooltip lists the first names; the toolbar shows «Вкладення (N)» for the model's own files.
- **No emoji font needed:** the toolbar, panel, tooltip, «when» chips and the default box icons are inline SVG line icons
  (`src/icons.rs`); a model's own emoji icon is drawn when the table has it and stays text otherwise. Descriptions render
  `code` and **bold** (built with `textContent`, never parsed as HTML).
- **Look:** a line takes the colour of its source (dark when several sources feed it, dotted purple when unknown),
  starts with a dot, and lines of one origin share one vertical lane (a bus) with a dot where they split; a label is a
  pill on the lane and is said once per target box. A box shows its time as a chip: ⏱ schedule, ⚡ on an event
  («по факту»), ❔ not stated. Format tags are coloured per format (W blue, X green, PPT orange-red, PDF red, TXT grey, TXT+IMG
  purple, IMG orange). A container has a header band, a colour by depth and the number of boxes inside («· N»). Put
  long names in `detail:` and keep `label:` to the abbreviation (КПБ, КББ). The page opens over `file://` fine in a
  real browser; some embedded previews show it as a static picture, then serve it with `python3 -m http.server`.
- **Leave parts out:** `tags: [bot]` on a container, source or box, then `--hide bot` (or `--hide kpb,staff`: any
  container id, box id, source id or tag, comma separated) drops them and their lines before the layout. An unknown
  token is an error. Validation runs on the whole model first.
- **Fold:** `--fold people,reports` (render and serve) folds a container into one box «icon name · N» (its sources into one source box); lines inside it go, lines in and out end at the folded box and repeats merge. The layout runs on the folded model, so the boxes below move up. The HTML page does the same in the browser: it embeds a WebAssembly build of the renderer (`crates/diagram-wasm`, stored as `crates/diagram/assets/diagram.wasm`), so the «−» toggles and «Згорнути все» relayout the picture without a server. The page checks at load that the wasm gives the same SVG (checksum) as the CLI and says so if the asset is stale. Rebuild it after changing the layout, fold or svg code: `just wasm-build` (`scripts/wasm.sh build`: build with the `wasm` profile, `wasm-opt -Oz`, copy, rewrite `assets/diagram.fingerprint`). The `wasm-check` hook (`scripts/wasm.sh check`) compares a SHA-256 of the engine sources the module is built from with that fingerprint and fails when they differ; the page's own checksum test still guards a page made by an old binary. Without wasm support the toggles only hide.
- **Edit mode:** the toolbar's «✎ Редагувати» lets you change label, icon, time, description, example, source colour,
  the export flag, line labels, and attach files (up to 4 MB) or links to a box. Edit mode belongs to
  `serve`, where the YAML is on disk; a static HTML has no «✎ Редагувати», «↶ Скасувати» or «⬇ Зберегти правки»
  (the legacy `<model>.edits.json`: `render` still applies one next to the model, `--edits FILE`, `--no-edits`; an edit
  naming a removed id is an error). Unsaved edits survive a reload (browser storage), edited boxes glow, «↶ Скасувати» drops them.
- **Share (`share`):** `evocaslab-atlas-diagram share model.yaml [--port N] [--bind ADDR] [--hide ID] [--fold ID] [--view V] [--tailscale] [--for MIN]`
  renders the page once and serves **only that page**, read-only: `GET`/`HEAD` of
  `/` and `/index.html` answer 200, every other path 404, every other method 405; there is no token and no write route
  (the page has no edit mode), and the page's CSP is joined by `X-Content-Type-Options: nosniff`,
  `Referrer-Policy: no-referrer`, `Cache-Control: no-store` (`src/share.rs`). It binds `127.0.0.1` and prints the URL;
  `--bind 0.0.0.0` (or one LAN address) is allowed, prints a plain-HTTP warning and lists this machine's addresses
  (`hostname -I`). It stops by itself after `--for` minutes (default 15, 0 = no limit). `--tailscale` first checks
  `tailscale serve status --json` (refuses when port 8443 is already served), runs
  `tailscale serve --bg --yes --https=8443 http://127.0.0.1:<port>`, and prints the `https://<machine>.<tailnet>.ts.net:8443/`
  URL from the status. On exit it runs `tailscale serve --https=8443 off` (not `reset`, so other serve entries stay);
  because Rust's std has no signal handler, a small detached `sh` guard (ignores Ctrl+C) does the same when the process
  is killed. It needs MagicDNS and HTTPS certificates on for the tailnet; otherwise `tailscale serve` fails and the
  message says so. Often the simplest share is the
  `render --format html` file itself (the page works from `file://`).
- **Edit server (`serve`):** `evocaslab-atlas-diagram serve model.yaml --open` serves
  the page on `127.0.0.1` and renders the files on every load. «💾 Зберегти правки» turns the edits into **line
  patches of the YAML** (`PUT /edits` → `src/merge.rs` → `src/patch.rs` `Set`/`EdgeSet`/`Title`/`AttachAdd`/`AttachDelete`):
  changing a label changes that one line, comments and order stay byte for byte, no sidecar is written. An uploaded
  file is stored beside the model in `<model>-files/` (name made safe, `name-2.ext` on a collision) and the YAML gets
  a relative `file:` entry (never base64); removing the attachment removes the entry and, when nothing else names
  it, the file. The patched YAML is parsed, loaded and validated before an atomic write; a refused edit leaves the
  YAML and the folder unchanged. «📝 YAML» opens the model's own text: «Перевірити й зберегти» validates it first.
  If the files on disk do not render, the page shows the error with the YAML to fix. Safety: loopback only, a random
  token in the printed URL on every request, a loopback `Host` check, writes only the model and `<model>-files/`,
  atomic writes, 24 MB body limit; one thread.
- **Legacy edits file:** `serve` start and `evocaslab-atlas-diagram merge-edits model.yaml` apply an existing
  `<model>.edits.json` to the YAML as patches (validated, atomic; embedded base64 files go to `<model>-files/`),
  move the JSON to `<model>.edits.json.bak` and delete the `.bak` after the next successful render. The render is
  identical before and after. One-line flow entries only, as in the examples.
- **Structure editing (`serve` only):** with edit mode on, «➕ Додати» adds a box, a source or a container (kind, column,
  sources, container) and «З'єднати» draws a line by clicking its start and its end box. The panel of a box, source or
  container moves it into another container or deletes it (its `edges:` lines go too); each line in the panel has «✕ лінія».
  The server turns every action into one small **line patch** of the YAML text (`POST /patch`, `src/patch.rs`: add,
  delete, connect, disconnect, move, rename, set a plain key, add/edit/delete a document part, several at once), so comments, order and every other line stay byte for byte; then the result is
  parsed, loaded and validated like the YAML dialog, and a patch that breaks the model (a box without a source, an edge
  to an earlier column, an unknown container) is refused with the reason while the file stays unchanged. Entries must be
  one per line in flow style, as in the examples. «Змінити ідентифікатор» renames an id in every reference (`sources`, `group`, `parent`, `edges`) (and in a legacy edits file, if one is still there).
- **Forms and dialogs (`serve`):** every question is a modal dialog (`dlg` in `html.rs`: labelled fields, text, multiline, select, checkbox, suggestion lists, `required` and `pattern` checks by the browser, Esc or a click outside cancels, focus returns to the button, a refused patch shows its reason inside the open dialog); the page never calls `prompt`, `confirm` or `alert` (a test checks). No form library: the page must stay one offline file, and the small builder covers the fields used.
- **Document parts and glossary (`serve`, edit mode):** a box's panel has «✎ Змінити частину» (name, format from all eleven, description, example, export flag), «✕ Видалити частину» and «➕ Частина документа»; the glossary panel («📖 Глосарій», shown in edit mode even when empty) has ✎, ✕ and «➕ Термін». Each is one line patch (`part_set`, `part_add`, `part_delete`, `glossary_add`, `glossary_set`, `glossary_delete`), validated before the write. The formats themselves are a fixed list in `model.rs`.
- **Drag and drop (`serve`, edit mode):** drop a file from the desktop on a box or a source to attach it (same 4 MB rule and the same save as the file field; outside edit mode a hint explains); drag a box or a source onto a container frame to move it there (a confirm dialog, then the `move` patch; Esc cancels, the drop target is outlined). Folded boxes and the unknown source are not draggable.
- **Manual nudge (`pos`):** a node or a division may set `pos: {dx: N, dy: N}`, an offset in pixels from its automatic
  place. Both must be multiples of 24 (the grid) within ±480; `validate` refuses anything else. The Columns and
  Layers layouts apply it (the portrait Bands layout ignores it). The canvas grows to keep a moved box on it, lines follow the box,
  and a box that would overlap another is clamped to the nearest free slot with a `evocaslab-atlas-diagram: warning:` line on
  stderr from `validate` and `render`. In `serve` edit mode, Alt+drag moves a box in 24 px steps and saves `pos` like
  any other edit (moving it back to 0,0 removes the key); Esc cancels. Limits: a large move across a column can still
  cross other lines, the server does not show the overlap warnings in the page, and the client-side relayout needs a
  wasm built from this version (`just wasm-build`).
- **Refresh from YAML (serve):** the page asks the server every few seconds whether the model file or a file beside it (examples, attachments) changed on disk; if so, the «🔄 Оновити» button turns amber and reads «YAML змінився: оновити». Clicking it (or the button at any time) reloads the page from the files; unsaved edits stay in the browser. A model that stopped rendering shows the error page, which reloads itself once the file is fixed.
- **Theme:** the toolbar's «🌓» button cycles auto (the system setting), light and dark; the choice is kept in the browser. Every dialog (add, YAML, glossary, confirmations) is one modal with a panel colour set in both themes.
- **Keyboard and screen readers:** boxes are focusable (Tab) with a focus ring and `aria-label` (label) plus `aria-description` (kind); arrows move between boxes (along lines, else by column), `L` / `Shift+L` focus the box's lines (aria-label «from → to: line»), arrows on a line go to its ends, Enter or Space opens the detail panel, Esc closes it and returns focus to the box. In `serve` edit mode: `E` or F2 opens the edit fields of the focused box, Alt+arrows nudge it 24 px (`pos`), Delete asks, then deletes it from the YAML. The code is the `a11y` block in `html.rs` (`STYLE_A11Y` for the CSS).
- **High contrast:** the toolbar's «◐ Контраст» toggles `html[data-contrast=high]` (black on white; white and yellow on black when the app theme is dark) for the canvas, panel, toolbar and dialogs; it follows `prefers-contrast: more` until chosen, then the choice is kept in the browser. Boxes keep their shapes and lines their dash patterns, so the picture reads in black and white; colours become outlines and black lines.
- **Controls:** one stylesheet (`STYLE_CONTROLS` in `html.rs`) gives every button, select, field and checkbox the same look, focus ring, pressed and danger states, light and dark.
- **Multiline text:** `detail:` (and part and attachment details) may hold line breaks: write `\n` in the quoted YAML string (a blank line makes a paragraph, lines starting with a dash read as a list); the panel shows them as lines, the tooltip shows the first four, and the edit box is a multiline field.
- **Glossary:** `glossary: [{term, full, detail}]` at the top level (unique `term`, written as in labels). The toolbar's «📖 Глосарій» opens the sorted list in the panel; a box whose label, description or part names use a term shows «term — full» under its description and in its tooltip. Keep `label:` to the abbreviation and put the meaning here.
- **Source rule:** a collector document or datum needs `sources: [division ids]` or `unknown: true`; `validate` fails
  with a fix hint otherwise. Unknown sources share one "Джерело невідоме" node and dotted purple lines.
- **Return lines:** an edge may also go to the same or an earlier column (the bot writes back into a report, a loop); it leaves to the right, runs below every box and comes in from the left. Only an edge from a box to itself is refused.
- **Layout:** four pinned columns (sources, collectors, outputs, consumers; the last only when there are consumers); one coloured trunk per source with
  branches to its targets; flow edges from collectors to outputs get one lane each. Forward edges run to a later column.
- **Fewer crossings** (Columns, `src/layout/order.rs`): boxes and sources start in file order; barycentre sweeps move each
  box, or a whole container (it stays contiguous), towards the boxes it links to; with the collectors in two columns
  whole containers may also move between the halves; the source lanes in the first gutter are swapped pairwise. Every
  candidate is laid out and its crossings counted (`layout::crossings`, `src/layout/cross.rs`); the file order is kept
  unless a candidate crosses less, and ties keep the earlier order. A source's branches to the second collector column
  share one corridor. Integers only, so the picture is the same in the wasm build. `tests/crossings.rs` records the
  counts (pipeline fixture: 170 in file order, 73 now; pilot: 28, 10).
- **Line style:** an edge may set `style: solid|dashed|dotted` and `width: 1..8` (default: solid 2.5, dotted for an unknown source); `serve` can patch both as edge keys. **Line end:** `arrow: none|open|filled|diamond` (default filled), also an edge key. **Language:** top-level `lang: en|uk` (default `en`) sets the language of the legend and column headings and the page's first UI language (a viewer's own choice, kept in the browser, wins); on the page the canvas language still translates a Ukrainian model. In edit mode the line list in the box panel has a style and a width select next to the label.
- **Cues:** colour per division, dotted = unknown or not covered, box shape = kind, labels on every box; a four-block key.
- **Views:** `--view <id>` keeps nodes whose `views:` list has it (empty = all); `full` shows everything.
- Same input gives byte-identical output; the golden is `tests/fixtures/golden-full.svg`
  (`UPDATE_GOLDEN=1 cargo test -p evocaslab-atlas-diagram` rewrites it; look at the SVG before committing).

The «Результати» column (and its heading) appears only when a box has `role: output`; consumers likewise.

Page guards: a CSP `<meta>` (`html::CSP`: `default-src 'none'`, inline script and `wasm-unsafe-eval`, `connect-src 'self'` for `serve`) is the first element of `<head>`; the module is decoded with `Uint8Array.fromBase64` when present, `atob` otherwise; the canvas is `role="graphics-document document"` with one tab stop for the boxes (roving `tabindex`, arrows move inside); `@media (forced-colors: active)` maps the canvas to system colours without the contrast toggle. `tests/page.rs` checks these, the size ceilings (wasm 995 KB, page 1.53 MB) and runs the committed asset in headless Chrome from `file://` and through `serve` (skipped with a message when `google-chrome` is absent).

Known limits: stubs and branches of different sources can run close together when boxes are many; containers hold boxes of one column only; the embedded wasm adds about 1.2 MB to every HTML page; PDF needs Chrome and prints the picture, not the panel.

## More page tools

- **Search** (`/`): dims everything that does not match a name, id, detail or tag and scrolls to the first hit (Esc clears).
- **SVG / PNG**: save the current view (folded containers included) as a file; **Карта** (`M`) shows a minimap, click it to jump.
- **Повний екран** (`Z`): hides the toolbar and the table, gives the canvas the whole window (and the browser's fullscreen when it allows it); **⤡ Вийти** or `Esc` or `Z` goes back.
- **Pan**: drag the empty background with the mouse.
- **Undo / redo** (`serve`): ↶ ↷ or Ctrl+Z / Ctrl+Y step through the saves of this server run (50 steps, in memory).
- **Drag in edit mode** (`serve`): drop a box on another box to put it before that one (and into its container, or to the
  top level when it sits outside every frame); drop it on empty space to take it out of its container; Shift+drag from a
  box to another adds a line. The `order` patch op moves one line in the YAML; in Columns the file order is the starting order
  and breaks ties, so a drop sticks unless another order crosses fewer lines.
- **Під екран**: narrow screen → containers folded and fitted to the width; wide → everything unfolded and fitted.

## Attachments: text, images, both

An attachment is a `file`, a `url`, a long `text`, or an image `file` with a `text` under it (not a file and a url
together). Text-only attachments need no file. The panel shows an image as a preview, and a long text as a block cut
to a few lines with «Показати все». In edit mode the attachment form has a text area: «Додати текст» saves it alone,
and a file chosen while it is filled gets it as its description.

The page's density switch «Щільно» (with the wasm) lays the boxes out tighter, so a tall picture fits a wide screen;
«Під екран» turns it on by itself for a wide window. Dragging a line only connects boxes, never sources or folded
containers.
- **Portrait (bands):** `render --orientation bands` (wasm request field `orientation: "bands"`) stacks the roles as
  horizontal bands (sources, collectors, outputs, consumers), wraps boxes into rows about 760 px wide and routes the
  lines down through the gaps between rows, for a phone screen. `columns` stays the default and is unchanged.
- **One box per group:** a top-level `layout: by-group` in the model starts it in the layers arrangement (an explicit
  `orientation:` or `--orientation` wins) and draws each top-level group as ONE frame, ordered left to right by the
  edges between groups; a box sits in its group's strip, its layer follows its chain inside the group. Group padding is
  22 px (14 px otherwise) and boxes get 6 px more room. A back line over more than one layer runs in its own lane above
  the picture (the longer line on the higher lane) instead of on tracks through every layer. A `kind: operation` with
  another role, or a `role: consumer` with another kind, is refused with the exact one-line fix. Example:
  `tests/fixtures/work-scheme.diagram.yaml`, pinned by `tests/by_group.rs` and its golden SVG.
- **Layers:** `render --orientation layers` (wasm request field `orientation: "layers"`, the page's orientation
  button cycles columns → bands → layers) is for models whose boxes chain through many steps, such as the Atlas
  views from `atlas export evocaslab-atlas-diagram`. Code: `src/layout/layers.rs`.
  - A model that starts in layers and has no sources (as those views are) has this layout
    only: the page shows no orientation button, and `columns` or `bands` asked for is drawn in layers with a warning.
  - Each box sits in the layer of its longest path from the boxes nothing points to, left to right; roles are
    ignored.
  - `wrap: N` in the model cuts the layers into rows of `N`. A line over a row break runs down a lane on the right,
    back through the channel under the row and into the next row from the left; a box nothing points to moves to the
    layer before the first box it feeds; a container has one frame per row it has boxes in.
  - A cycle is broken by a depth-first search in file order. The edges it drops are drawn as back lines: they leave
    on the left and come in from the right.
  - A line that skips layers gets a level track through each layer it skips, so it never runs through a box.
  - Barycentre sweeps reorder each layer, and every candidate is scored by `layout::crossings`. The file order is
    kept unless a candidate crosses less. The atlas sample has 0 crossings (10 in file order) and the pipeline
    fixture 11 (51); `tests/layers.rs` records both.
  - Members of a container stay adjacent in every layer and get one frame.
  - Lines are orthogonal, one lane each in the gutter between two layers. A label sits on the level run just out of
    its box, so labels never stack.
  - The key is one small row with only the shapes in use and the flow line.
  - Folding, `--hide` and `pos:` nudges work as in Columns, warnings included.
  - Limit: a box sits level with its predecessors, so a frame spanning two layers can leave empty room inside.
- **By group, routed:** `orientation: by-group` in the model, `render --orientation by-group` or wasm request field
  `orientation: "by-group"`. Each top-level container is one frame; the frames stand left to right in the order the
  lines between them say. It is not the picture of the key `layout: by-group` (above, **One box per group**), which
  arranges in layers with back lines above. Opt-in: the other layouts and their goldens are unchanged.
  Code: `src/layout/groups.rs`; golden `tests/fixtures/golden-by-group.svg` from `tests/fixtures/by-group.diagram.yaml`
  (`tests/orientation_by_group.rs`).
  - Frames get columns by the longest path over the lines between them (a cycle is broken by a depth-first search in
    file order); frames of one column stack, each near the frames that feed it. Inside a frame the boxes stand in steps
    by the longest path over the frame's own lines; roles are ignored. A box outside every container is a frame of its
    own, drawn without a border.
  - Lines are routed on an 8 px grid by a cheapest-path search that never enters a box and pays for bends, for running
    along another line, for crossing a foreign frame and for a frame's header, so they keep to the gutters. A forward
    line leaves the right side of its box and enters the left side of its target; lines passing a foreign frame have a
    corridor just under the frames.
  - Return lines (the ones a cycle drops) leave the bottom of their box, run down to one band of lanes under all frames
    and up into the bottom of the target, one lane each, nested so the shortest is nearest the frames.
  - Labels lie level on a pill (6 px padding around the text, `FrameTheme::label_pad`) on the longest run of the line
    that has room; a pill never meets a box, a frame's header or border or another pill, and the spot crossed by the
    fewest other lines wins.
  - Spacing lives in one place, `layout::FrameTheme::DEFAULT`: frame padding 24 px, header 48 px, box width 176 px, gap
    between boxes 32 px, step gutter 112 px, frame gutter 144 px, stacked frames 64 px apart, lanes 32 px apart.
  - Limits: nested containers get no inner frame (their boxes still list them, so `--fold` and the panel work);
    `pos:` nudges are not applied; the page's orientation button shows «Columns» for a by-group page and a click goes
    to columns, then bands and layers (by-group comes back with a reload; folds relayout in by-group); a long chain makes a wide picture (no wrap yet).
- **Canvas theme and language:** the toolbar has a second theme button (🖼️) and a second language button for the drawing
  alone; both default to the app's setting (`=`) and are remembered in the browser.
- **Page text:** the controls are written in English in the HTML; `src/i18n.js` holds the English-to-Ukrainian
  dictionary, applied only when the page language is Ukrainian. `tests/i18n.rs` checks that every control text has an
  entry.

## File name, JSON Schema and editors

- **Name:** a model is `name.diagram.yaml` (the sub-extension says what the file is, so editors and tools can pick it
  by pattern). Every command (`validate`, `views`, `render`, `serve`, `diff`, `merge-edits`) reads any path, so old
  names such as `model.yaml` keep working; `tests/extensions.rs` covers `m.yaml`, `m.yml` and `m.diagram.yaml`. The
  edits file is still `<name>.edits.json` beside the model (`name.diagram.edits.json`).
- **Schema:** `evocaslab-atlas-diagram schema [-o FILE]` prints the JSON Schema generated from the model types (`src/model.rs`,
  `schemars` behind the default `schema` feature; the wasm build leaves it out). The committed copy is
  `schemas/diagram.schema.json`; `tests/schema.rs` (part of `cargo test`, so of the `cargo-test` hook) fails when it is
  stale. Regenerate: `cargo run -p evocaslab-atlas-diagram -- schema -o crates/diagram/schemas/diagram.schema.json`.
  `validate` stays the authority: the source rule and references are not expressible in a schema.
- **Editor completion and errors:** put this first line in the model (the path is relative to the file):
  `# yaml-language-server: $schema=../../schemas/diagram.schema.json`.
  Or map the pattern once. VS Code (Red Hat YAML extension):
  `"yaml.schemas": {"crates/diagram/schemas/diagram.schema.json": "*.diagram.yaml"}`.
  JetBrains: Settings, Languages & Frameworks, Schemas and DTDs, JSON Schema Mappings, add the schema file with the
  file name pattern `*.diagram.yaml`.

## Behaviour diagrams: flowchart, state, sequence

A `*.diagram.yaml` with a top-level `kind: flowchart | state | sequence` is a behaviour model (no `kind` = the
information model above). `validate` and `render` take both; `render` writes SVG.

- **flowchart / state:** `nodes` (`id`, `label`, `shape`: process, decision, terminal, state, start, end), `edges`
  (`from`, `to`, `label`), `direction: TB | LR`. A decision's exits must be labelled; a `start` has no incoming edge.
  Layout is a deterministic layered one (back-edge reversal, longest-path ranks, barycentre ordering, orthogonal
  arrows with their own ports and lanes); same input, same bytes.
- **sequence:** `participants` and ordered `steps` (messages `from`/`to`/`label`/`style: call | reply | async`, notes
  `note` + `over`).
- Every SVG has `<title>`, `<desc>` (`description:` or a generated one) and `role="img"`.
- **Content in several languages (i18n):** any `title`, `description`, `label` or `note` is a plain string or a map from
  language code to string (`{uk: "так", en: "yes"}`). `lang:` at the top is the default language: plain strings are
  written in it, it is the fallback, and every map must contain it (`validate` refuses otherwise). `render --lang en`
  picks a language; the order is the code (`en-GB`), its base (`en`), the default `lang`, then the first translation, so
  a missing translation never leaves a hole. The SVG gets `lang="…"`. `validate` lists the languages used.
  The information model still translates only the renderer's own texts (`lang: uk | en`), not its content.
- **Schema:** `evocaslab-atlas-diagram schema --behavior -o crates/diagram/schemas/behavior.schema.json` (`tests/behavior.rs`
  fails when the committed copy is stale). Fixtures and golden SVGs: `tests/fixtures/behavior/`; regenerate the goldens
  with `UPDATE_GOLDEN=1 cargo test -p evocaslab-atlas-diagram --test behavior` and look at the SVG before committing.
- Limit: text width is a per-character estimate, and edge lines are not obstacles for edge labels.
