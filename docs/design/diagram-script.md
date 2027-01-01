# One script for atlas drawings: atlas's own and the shared `ui-diagram`

Read 2027-01-01: atlas `32bacb0` (`crates/diagram/src/flow/interactive.js`, `flow_page.html`, `html.rs`) against
[`@evocaslab/ui`](https://github.com/evocaslab/ui) `a20c67c` (`src/static/diagram.js`, `docs/diagram.md`).

## Decision

- **The standalone `--interactive` SVG keeps atlas's script** (ui question 194, option 1). The script is inside the
  `.svg` file; `ui-diagram` is an HTML element with HTML buttons and cannot run in a bare SVG document.
- **An HTML host uses `ui-diagram`** on an atlas picture drawn without `--interactive` (the `embed` output and
  `render --id-prefix` carry `data-atlas`). See the trunk gap below before using it on a C4 view.
- **atlas's own HTML pages do not use it yet**, for the reasons below.

## What each has

| | atlas `interactive.js` | shared `diagram.js` |
| --- | --- | --- |
| Runs in | the SVG file itself, or a page (`PAGE_SCRIPT`) | an HTML page (`<ui-diagram>`) or Vue (`UiDiagram`) |
| Path highlight, pin, arrow-key walk, Escape | yes | yes |
| Pin or hover a **line** and its label | yes | no |
| C4 trunk (`data-to="a b"`) | read as several boxes | read as one id, so the targets are not reached |
| Steps | play, pause, replay, step, slider, loop, speed, moving lines | previous, next, play |
| Controls | drawn in the SVG, copied with it | HTML buttons around it |
| Zoom, pan, fit | no | yes |
| Box description tooltip | no (controls only) | yes (`<desc>` or a JSON block) |
| Events for the host | none | `ui-diagram-select`, `destroy()` puts the markup back |
| Words | English, Ukrainian | English, Ukrainian |
| Reduced motion, print | nothing runs by itself; bar and tooltip hidden | no play button; picture unzoomed |
| Size (script and style, unminified) | about 40 kB | about 26 kB |

## Why atlas's HTML pages keep their own

- **Flowchart page** (`flow_page.html`): its lane headers are buttons that fold a lane. `ui-diagram` removes `role` and
  `tabindex` from everything that is not a box, so folding would be lost to the keyboard and to screen readers. It
  also needs to re-mount after each fold. Vendoring waits for `ui-diagram` to leave a host's own controls alone.
- **C4 page** (`html.rs`): an editor with filters, compare and re-layout, which `ui-diagram` states are out of its
  scope, and it draws trunks, which `ui-diagram` does not follow.

Revisit when both gaps are closed in `@evocaslab/ui`; then vendor `diagram.js` and `diagram.css` at a pinned tag, so
the page stays one file.

## What covers keyboard, print and no script here

No script changed with this note, so its tests stand: `crates/diagram/src/interactive.rs` (keyboard contract, trunk
targets, print and reduced-motion rules), `interactive_adds_hooks_style_and_script_and_the_static_picture_stays_plain`
in `flow.rs` (the picture without the script) and `crates/diagram/tests/page_ui.rs` (the C4 page's keyboard).

folio holds its own copy of `interactive.js` (`crates/folio-core/assets/atlas/`); it is not covered by this decision.
