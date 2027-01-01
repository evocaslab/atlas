# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Fixed
- `walk` refuses a workspace with errors, and `init` on a file or an unreadable folder exits 2.
- `drift` and `check-tags` accept a `paths:` entry that starts with `./`, and see a file name that one context uses twice.
- Diagram flow and state charts: self-loops of one box are drawn apart and touch a decision's edge; stems of
  neighbouring decisions no longer overlap; label numbers do not repeat across composite boxes; folding keeps the
  parallel arrows elsewhere; no empty label box between wrapped rows; loops to different targets, and arrows from one
  point, no longer run on top of other lines.
- Diagram `bands` layout: room for the arrow head above a wrapped row, and the folder icon on a container without one.
- Diagram page: the panel lists members once, and the keyboard follows a trunk with several targets.
- Diagram `diff`: several lines between the same two boxes are compared one by one (`a>b`, `a>b#2`), a removed source
  of a box that stays is drawn, and `--git-rev` no longer fails when a file the old model used has been deleted.
- `query` and `summary` refuse a workspace with errors and print them, instead of answering from a partly loaded model.
- Diagram: folding a container with a collector box inside keeps the source lines.
- `docs/format.md` says that flow arrows of a kind without a meaning are grey.
- `drift` sees every module and name of a Python import line, also `from pkg.mod import x` and `import os, mod`.
- `validate` accepts a relation verb such as `yes` or `no`, and reports missing translations of timeline step
  elements and of a relation's `description`.
- Diagram: folding a container no longer fails validation for a line that named its frame; a glossary edit keeps the
  list's indent; a comment inside a multi-line entry is named as the reason an edit is refused.
- Diagram page: Path mode no longer dims the path itself, a one-layout model keeps the layout button hidden, and
  turning editing on redraws the open model or line panel.
- Diagram flow charts: a loop-back line no longer runs through a note, neither leaving its box nor entering its
  target, and a narrow self-loop label no longer takes away the room of a wider one on the same box.
- Diagram: a line label wider than the portrait (`bands`) layout no longer stops the render, and `diff` accepts two
  valid models where a source became a box.
- Diagram page without the wasm module: the hint on a collapsed container follows the canvas language.
- `evocaslab-atlas --help` shows `--format svg` in the example that writes an SVG file, and `docs/format.md` is
  corrected on `kind` in box views, the Mermaid exports and `direction`.
- Diagram `serve`: a model given as a bare file name offers a reload when a file beside it changes.
- Diagram `share`: the printed address matches `--bind`, also for a LAN or IPv6 address.
- Diagram: a PDF render removes `.edits.json.bak`; `diff --hide` of a source and `diff --fold parent,child` work.
  In the library, `diff::narrow` validates the models now and `diff::layout_marked` does not.
- Diagram pictures: a self-loop label in a left-to-right chart, a long line across several columns, an arrow from a
  decision to a wide bar, and the band headings when a band is empty.
- Diagram page: editing a name keeps the close button, and a page without the wasm module raises no script error.
- Diagram: `--documents none` and `marked` now keep withheld examples and attachment texts out of the whole HTML
  page, including the model embedded for re-layout. Such a page no longer carries unmerged edits.
- Diagram: editing a model no longer corrupts the YAML when the last entry spans several lines, a section is written
  `[]`, or the model's `attachments:` is a block list (now refused).
- Diagram: removing an attachment or changing a part of a node written over several lines now works; a `file:`
  attachment over 4 MB is refused at load; after a redraw the fold button keeps its label.
- Diagram: `members` on a `kind: source` node is an error instead of being dropped.
- `validate` reports a parent cycle only at its members, and a bad relation id also when an end is imported.
- `walk --answers` prefers the answer given for the whole id; flow views no longer draw a lane's element as a box;
  `diff` sees a changed workspace `line_style` or `corner_radius`; `query drift <context>` counts only that context's
  declared couplings; `init` no longer reads a table name from a later line.

### Added
- Diagram: an opt-in `orientation: by-group` (also `render --orientation by-group`) draws each top-level container
  as one frame, the frames left to right in the order of their lines. Every line is routed around the boxes, return
  lines run on nested lanes under the frames, labels lie level on pills with 6 px padding that touch no box, and the
  spacing is set in one place, `layout::FrameTheme`. `Orientation::ByGroup` and `LabelTurn::Pill` are new. It is a
  separate picture from the model key `layout: by-group`, and other layouts are unchanged.
- A composite GitHub action (`uses: evocaslab/atlas@<sha>`): downloads the release binary, verifies its attestation and
  runs `check`.
- An `atlas-check` hook for prek and pre-commit (`.pre-commit-hooks.yaml`): runs the installed `evocaslab-atlas check`.
- Diagram models: a source may say `color: auto`. The renderer then picks its colour from a fixed palette of eight, so
  that sources whose lines meet do not look alike; written colours never change. `validate --write-colours` prints the
  choice. In the library, `layout::PALETTE`, `layout::assign_auto_colours`, `colour::closest` and
  `Model::auto_colours` are new; code that builds a `Model` by hand sets the new field.

### Changed
- `evocaslab-atlas` exits 2, not 1, when it could not check: `atlas.yaml`, a `--repo-root`, `--services` or `--page`
  file or the `init` repo is missing or unreadable. Findings stay 1. A `--repo-root` or `--services` that does not
  exist is now refused, where `check` judged without it.
- YAML parse errors are worded by the new parser version (`serde-saphyr` 3.1): for example, the list of expected fields
  now puts each name in backticks.
- `check` and `check-tags` report `dangling-path` for a `paths:` glob that matches no file, not only for a missing
  folder.
- An edit that sends attachments for a source or a container is refused, and the page no longer offers them there; they
  were dropped without a word. An edits file saved before with such attachments is now refused: remove its
  `add_attachments` and `drop_attachments` keys there.
- The drift check and `atlas init` count `[target.*.dependencies]` and resolve renamed dependencies to the real package.
- Library: `layout::Layout` has a `view_id` field.

### Fixed
- The messages of `init`, `validate`, `context-map`, `failures` and the exports name the command as it is installed,
  `evocaslab-atlas`.
- `context-map --write` and `failures --write` replace the page in one step, so a crash or a full disk no longer
  leaves a hand-written page half written. A read-only page is refused.
- A missing `atlas.yaml` says to run `evocaslab-atlas init`; `--help` ends with an example.
- `diff` lists a timeline view as changed when an element named only by its steps changes.
- `drift` reads a `crate` source that is a folder at the root or a top folder, not only one under `crates/`.
- A page rendered with `--view` asks its layout engine for the view's id, not its title, so relayout works.
- Saves made in a served page can be undone. A save that removes an attachment deletes its file and clears the history.
- Deleting the last source of a box that names no `role` marks it `unknown`, and a box already `unknown: true` is left
  alone.
- Folding a container that holds both boxes and sources gives them two ids and a model that validates.
- The wasm fingerprint covers the scripts and styles the engine compiles in.
- Drift gives a file to the context with the narrowest matching path, and reads a dependency table whose header has a
  comment.
- `diff` reports a change in any field of an element, relation or view.
- `walk` takes an answer for an arrow that has both a label and a guard.
- Hovering or clicking around a trunk with several targets follows each of them.
- The HTML page has a main landmark and a heading, and screen readers get a name in English or Ukrainian for the undo,
  redo, layout-warnings and canvas-language buttons. Keyboard focus on buttons and fields is an outline, which stays
  visible in forced-colours mode.
- The link name and link URL inputs in the HTML attachment editor carry accessible names in English and Ukrainian.

## [0.2.0] - 2026-12-24

### Breaking changes
Details are in the sections below.
- `check` and `check-tags` are stricter: a `depends-on` relation between crates that Cargo no longer has is the error
  `stale-dependency`.
- A `covers` of kind `crate` now sees every workspace member, and counts a `crate` tag without the `crates/` prefix.
- A diagram model without `lang:` is now English; write `lang: uk` to keep the Ukrainian page.
- Box views are drawn in layers only: the `columns` and `bands` layouts are no longer offered.
- Pictures change: flow views, flowcharts and box views with toned kinds are laid out and coloured differently.
- Library: public types gained fields (`Relation`, `Element`, `View`, `Edge`, `FlowEdge`, `FlowNode`, `FlowChart`,
  `render::Options` and more), and the constructors of `Finding` take a `Code` first.

### Changed
- `render --id-prefix` also writes an element's `tags` on its box as `data-atlas-tags`, so a page can style or find
  boxes by tag. Output without the flag is unchanged.
- **Stricter `check` and `check-tags`:** a relation `<from>--depends-on--<to>` between two `crate`-tagged elements
  that Cargo no longer has is the error `stale-dependency`. Remove the relation, add the dependency, or name the
  link with another verb. Elements that share a crate, or that are both compose services, are not judged.
- `init` writes `covers: [{kind: crate, match: "*"}]` into the overview view, so `check` warns about a crate added
  later (an error under `--strict`). A model drafted earlier gets this once you add that line yourself.
- A `covers` of kind `crate` sees every workspace member, not only the folders of `crates/`, and a `crate` tag
  without that prefix now counts for it. `[workspace] exclude` is left out, by `init` too.

### Added
- `render --links <kind>` (SVG with `--id-prefix`) makes a box a link to its element's first link of that kind, in
  flowcharts and box views, for keyboard and screen reader too. Only relative, `http`, `https` and `mailto` targets
  are drawn; another one is an error. In the library, `render::Options` gained `links`.
- Box views: a line coloured by its `kind` also takes a pattern (bad dashed, warning dotted), and the key names each
  such kind. This changes existing pictures that use toned kinds. In the library, the diagram model's `Edge`,
  `layout::PlacedEdge` and `layout::KeyEntry` gained a kind, and `flow::tone_pattern` is new.
- A GitHub release shows that version's section of this file as its notes, in place of generated ones.
- `evocaslab-atlas-diagram validate` and `render` report two sources whose lines cross or run side by side in colours
  that look alike, one line per pair with the `OKLab` distance and the vision (normal, protanopia, deuteranopia,
  tritanopia). It is a note instead of a warning when only a colour-vision deficiency confuses them, because their
  marker shapes differ. In the library, `layout::colour_clashes` and `colour` are new.
- Lines that join the same two boxes in the same direction and look alike draw as one line with a count badge, in box
  views and flow views; the side panel of a box view still lists each one. Box view lines with different descriptions
  stay apart, so each keeps its hover text. In the library, `model::Edge`, `flow::FlowEdge` and `layout::PlacedEdge`
  have a new `merged` field.
- A relation can carry a `description` (and `description-labels`): box views show it when you hover over its line, in
  the SVG and the HTML page. The diagram model's edges have the same field.
- The agent skill has a "No model yet" section: draft a first model from a plain description (`init` or by hand,
  `validate`, `render` one view, confirm names before `sources` tags), with a worked example in
  `docs/examples/from-description/` that a test validates and renders.
- `evocaslab-atlas --version` names the commit it was built from (`0.1.0 (1a2b3c4d5e)`), so an old installed binary
  shows as old. A build from a source tree without git data prints the version alone.
- A release carries prebuilt `evocaslab-atlas` archives for Linux, macOS and Windows, with `SHA256SUMS` and provenance
  attestations.
- A docs site at https://docs.evocaslab.com/atlas/ (install, a first run, tasks, the CLI reference and the existing
  docs as pages), built by `just docs-site` from `docs/site/` and `docs/*.md` and deployed by the `pages.yml` workflow
  (the maintainer still has to switch GitHub Pages on).
- Every file now states its licence and copyright holder (`REUSE.toml`, `LICENSES/`); the licence terms are unchanged.
- `export plantuml` writes flow and state views as PlantUML state diagrams and other views as nested boxes. In the
  library, `export::plantuml` is new.
- Flow views: an end node shows its outcome's name (a double-bordered pill; an unnamed one stays the ring and dot),
  the branches of a decision leave from different corners of the diamond, every arrow label has the same frame, and a
  decision's guard moves along its line rather than become a number in a key. The legend's "end" sample is the same
  pill when ends are named. This changes existing flow pictures.
- Interactive flow and box views start with one "Show the flow" button that opens the controls and starts the run, and
  the picture's background now reaches under the controls and the hint line.
- Flow views list their swimlanes in the order the flow runs; a source nothing leads to (a timer) stands beside the step
  it feeds. This reorders lanes in some existing pictures.
- `wrap` cuts long flowchart and state views into rows too, where a single arrow goes from one step to the next (not
  in views with lanes). `validate` warns (`direction-ignored`) about a box view whose `direction` is not `LR`, which `render` ignores. In the library,
  `flow::FlowChart` gained `wrap`.
- Elements take `limit`, `took` and `effect`. A flow or box view draws them as their own rows under the title, and
  marks a measured time over the limit; a value a step does not have gets no row. The dev-flow model now has short tier names and these rows. In the library,
  `model::Element` and `flow::FlowNode` changed (`flow::Tier` is new).
- Flow views: a label with no free stretch of its line is now a number on the line, with the words in a key below the
  picture. This moves labels in existing flow pictures.
- The diagram library takes the `layout: by-group` frame padding and box gap as `layout::GroupTheme`
  (`layout::layout_themed`); the defaults are unchanged.
- Diagram model: `layout: by-group` draws each top-level group as one box in the layers arrangement, ordered left to
  right by the edges, with roomier group padding, and long back lines in lanes above the picture. The `Model` type
  gained `layout` and `start_orientation()`.
- A node whose `kind: operation` and `role: consumer` do not match now gets the one line to write in the validation
  message.
- Timeline steps accept an optional `actor` label. SVG and HTML show one lane per actor, with elapsed times
  and a numbered step list. The `diagrams` hook refreshes the dev-flow example. The Rust types
  `TimelineStep` and `timeline::Step` gained `actor`.
- Box views: a relation can be coloured, by `color: "#RRGGBB"` or by a `kind` that says how it went (`pass` green,
  `blocked` red, `retry` orange; the view's `kind-tones` sets it). The label's frame, start dot and head take the
  line's colour. New finding `relation-color`; in the library `Relation` gained `color` and the diagram model's `Edge`
  gained `color`. The dev-flow model uses both.
- A `decision:` block is now readable in the picture: what it tests and how it picks stand under the question, in the
  SVG and in the Mermaid flowchart. LikeC4 and Mermaid box views write each outcome's guard and `[else]` on its arrow.
- `walk` starts a path for every answer of a `pick: any` decision, and takes a numbered guard of a `pick: first` one
  by its name.
- Flow views: arrow colours mean something. A kind that says how it went (`pass`, `refused`, `retry` and the like)
  is green, red or orange; a view's `kind-tones` sets it for any kind; other kinds never take those colours. New
  finding `kind-tone`. In the library, `flow::FlowChart` gained `tones` and `model::View` gained `kind_tones`.
- Flow views: an arrow's label sits on its own line, with a chevron that points the way the arrow goes. A label of
  more than two lines, or one with no free stretch of its own, stays beside the line. Gaps between steps grow a
  little to make the room.
- Flow views: `lane-icons` puts an icon on a lane's heading (a stage, a team); a lane that is an element shows its own.

- An element may name an `icon` (a drawn icon or its emoji, `none` for no icon), drawn in flow and box views; new icons
  `check`, `cross`, `upload`, `merge`, `tag`, `pencil`; new finding `icon`. Decisions in flow views now carry a
  `question` icon by default. In the library, `model::Element` and `flow::FlowNode` gained `icon`.
- A view with `style: timeline` draws one example run: a row per step with the time it took, its limit and whether it
  kept it, on a logarithmic scale. In the library: `model::View` gained `steps`, and `diagram::timeline` is new.
- A relation can say its `kind`. Flowchart views draw each kind in its own colour and line pattern (light and dark),
  frame the arrow's label in the same colour, light both on hover or focus, and name the kinds in the legend. In the
  library, `model::Relation` and `flow::FlowEdge` gained `kind`. Parallel relations of different kinds share a plain
  arrow whose label lines name the kinds.
- Several SVGs can share one page: `render --id-prefix [p]` starts every id with the prefix, gives each box the id
  `<p>/<element id>`, marks the root with `data-atlas` and a box with an inside view with `data-atlas-view`;
  `interactive::PAGE_SCRIPT` runs all of them from one copy. Output without the flag is unchanged. In the library,
  `render::Options` gained `id_prefix`.
- A long chain in a box view can be drawn in rows: `wrap:` on the view (columns per row, or a shape such as `"16:9"`)
  and `render --wrap`, which overrides it. The diagram model takes `wrap: N` with the `layers` orientation. In the
  library, `render::Options` gained `wrap` and `export::DiagramNotes` gained `warnings`.
- The crates live in this repo: `evocaslab-atlas` (model, CLI), `evocaslab-atlas-diagram` (renderer, CLI behind the
  `cli` feature) and `evocaslab-atlas-diagram-wasm` (the page's layout engine).
- `validate`, `check-tags` and `check` take `--json`: one object with a `diagnostics` list (severity, rule code, file,
  line, message, fix). In the library, `Finding` gained `code` and `line`, and its constructors take a `Code` first.
- `evocaslab-atlas agent-help`: the commands, flags, exit codes and the JSON contract as plain text.
- `schema_version` (now `1`) in every `--json` output.
- `docs/architecture/dev-flow`: the path from commit to release as an atlas model, and the dev-flow section in AGENTS.md.
- CI, the gate (`just q-check`), synthetic sample models and golden files.
- `docs/design/readability-and-decisions.md`: the plan for arrow labels, icons and decision blocks.
- In the library, `flow::Audit` gained `shared_labels`: labels on a stretch that two or more arrows run along, and
  `far_guards`: labels of a decision's outcomes that sit far along their line from the diamond.
- A relation may say `default: true`: the `else` outcome of a decision, drawn with a slash and `[else]`, taken by
  `walk` for an unmatched answer, and checked by the new finding `decision-default`. In the library, `flow::FlowEdge`
  gained the field `default`.
- An element tagged `decision` may carry a `decision:` block (`pick: one|first|any|race`, `on`, `cases`). A flow view
  shows how it picks in the node's tooltip, `pick: first` numbers the guards in the Mermaid export, and the new
  findings `decision-pick`, `decision-cases` and `decision-guard` check it. In the library, `model::Element` gained
  `decision`. `walk` handling of `any` and `race` is not built yet.
- Flow views may set `lane-order` and `lane-title` (with `lane-title-labels`): the swimlanes in a stated order, and a
  heading that says what they are. New finding `lane-order`. In the library, `flow::FlowChart` gained `lane_title`.

### Changed
- Timeline pictures widen to fit the longest step title, verdict, note or heading, so no title is cut off on the right.
- A default arrow that already has a label no longer gets `[else]` after it in the exported text; an unlabelled default
  arrow keeps it.
- Flow charts draw every neutral arrow kind in grey (green, red and orange keep their meaning); the line pattern and
  the legend tell kinds apart. This replaces the blue, purple and plum colours of earlier versions.

- A flowchart label sits on a stretch where only its own arrow runs, so it can be matched to its line without colour.
  Left-to-right charts with several arrows out of one box are a little wider to make that room.
- The label of a decision's outcome (`yes`, `no`) stays near its diamond instead of the middle of a long line.
- `repo-registry` in `atlas.yaml`: the folders and files where `check-tags` looks up a `repo` tag (default
  `[repos, registry/shared]`, the earlier fixed layout).
- A diagram model without `lang:` is now English: the legend, column headings and captions, and the page's first UI
  language (a viewer's own choice, kept in the browser, still wins). `lang: uk` keeps the Ukrainian page; the edit
  panel now writes `lang: uk` and clears the line for English.
- The page's toolbar, panels and dialogs are written in English in the HTML; the in-browser dictionary now turns
  English into Ukrainian and runs only when the page language is Ukrainian.
- Calmer highlight in interactive flowcharts: the chosen box has a 2 px border and the rest fades to 55 % opacity, so
  its text stays readable.

### Security

- `query drift` reads only paths inside the repo root: a model path that is absolute or holds `..` is skipped.

### Fixed
- Box views exported as a diagram model are drawn in layers only: the `columns` and `bands` layouts clipped and
  overlapped their labels, so the page no longer offers them, and asking for one draws layers with a warning.
- Box views (layers layout): a relation whose end is a frame is drawn, up to the frame's border; before, it was left
  out (the `render` note listed it). An `evocaslab-atlas-diagram` edge may carry `from_frame` / `to_frame` (a group
  around its end box), which is how the export says it; in the library, `model::Edge` gained both.
- Box views: a frame's heading draws its folder icon as a small drawing, not as an emoji, so PNG exports without an
  emoji font no longer show an empty box there.
- State charts, top to bottom: the title of a composite stands clear of the arrows that cross its top edge; the title
  moves to a side and the frame grows when it has to.
- Flowcharts: a loop back from a decision (a refused gate) no longer shares the diamond's corner with the arrow that
  goes on.
- Flowcharts: a flow reads from its start dot even when an arrow loops back to it; before, such a chart could start in
  the middle and draw its main line backwards.
- Flowcharts: the arrows out of one box no longer share a first stretch; each leaves from its own point, so a line can
  be followed from its box to its label.
- Flowcharts: an arrow that loops back no longer starts on the arrow that goes on from the same box.
- Swimlanes of a flow that loops back to its start are ordered from the `initial` node, not from whichever element
  sorts first.

- Flowchart arrow labels sit closer to their lines, and charts drawn left to right, right to left or bottom to top
  now spread labels apart as top-to-bottom ones do, so labels no longer lie on each other there.

## [0.1.0]

- Version set in `Cargo.toml`; not released or published.
