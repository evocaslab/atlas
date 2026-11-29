---
id: B-261129-flow-layout-long-function
status: todo
requested: 2026-11-29
area: review
size: m
priority: -5
request: R-2611100211-6888
---

# flow.rs: one 1170-line `layout` function behind a module-wide `too_many_lines`

Found while closing B-261110-large-modules-in-moved-crates. `crates/diagram/src/flow.rs` starts with a module-wide
`#![expect(clippy::too_many_lines, ...)]`, the only such suppression in the workspace; it hides `fn layout` (about
1170 lines: layers, ordering, x positions, loop-back lanes, routing, labels, composites in one body). The earlier smell
scan said no `too_many_lines` suppression existed; this one does.

## Done when

- `fn layout` is split by Extract Function along its phases (layers and order, x positions, lanes, routing, labels,
  composite frames), one technique per commit, and the module-wide `too_many_lines` expect is gone or narrowed to
  a named function with its own reason.
- The flow tests and every golden pass unchanged and stay byte-identical.
