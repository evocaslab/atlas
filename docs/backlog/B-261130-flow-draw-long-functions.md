---
id: B-261130-flow-draw-long-functions
status: todo
requested: 2026-11-30
area: review
size: s
priority: -10
request: R-2611300918-50ec
---

# flow: three functions over 100 lines behind their own `too_many_lines` expects

Found while closing B-261129-flow-layout-long-function. Removing the module-wide `too_many_lines` expect from
`crates/diagram/src/flow.rs` showed three more long functions it had hidden; each now carries a function-level
`#[expect(clippy::too_many_lines, reason = "...")]` that names this item:

- `crates/diagram/src/flow/draw.rs` `fn draw` (about 240 lines: boxes, routes, labels of one level),
- `crates/diagram/src/flow/draw.rs` `fn write_svg` (about 135 lines: head, styles, levels, legend),
- `crates/diagram/src/flow.rs` `fn align_links` (about 120 lines: the run pass and the single-slot pass).

## Done when

- Each is split by Extract Function along its steps, one technique per commit, and its `too_many_lines` expect is gone.
- The flow tests and every golden (`golden-flow-layout.txt`, `behavior/golden-*.svg`) pass unchanged.
