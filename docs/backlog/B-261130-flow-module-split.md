---
id: B-261130-flow-module-split
status: todo
requested: 2026-11-30
request: R-2611301149-de2f
area: review
size: m
priority: -10
---

# flow: split the 3,700-line `flow.rs` into modules by phase

Found while closing B-261130-flow-draw-long-functions. No function in `crates/diagram/src/flow.rs` is over clippy's
line limit any more, but the file is still about 3,700 lines, a Large Module smell the lints do not count. It holds
several phases that already have clear seams: styles and text (`Role`, `paint`, `wrap`, `plain`), box sizes, the
horizontal passes (`straighten_chains`, `pav`, `align_links` with `Aligner`), layering and ordering (`layers`, `slots`,
`order_layers`, `barycenter_sweeps`, `place_x`), lanes, and arrow routing (`Grid`, `channels`, `route_*`, labels).
`draw`, `fold` and `lines` already live in `flow/`.

## Done when

- `flow.rs` keeps the public entry points (`render`, `audit`, `plain`) and the shared types; the phases move to
  `flow/<phase>.rs` by Move Function, one module per commit ("refactor: move function"), nothing renamed or changed.
- The flow tests and every golden (`golden-flow-layout.txt`, `behavior/golden-*.svg`) pass unchanged.
