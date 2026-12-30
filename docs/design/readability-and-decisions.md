# Readability of arrow labels, icons and decision kinds

Status: proposal, 2026-12-07. Not built. Scope: flowchart views (`style: flow`, `state`, activity pictures); box views
ignore all of it unless said. Claims carry **strong** (primary source or measured here), **moderate** (good secondary
source or repo code read once) or **weak** (memory or one vendor page).

## Problem, with evidence

Rendered on main at `bc77f08` with `render <view> <ws> --format svg`, rasterised at 1600 and 420 px wide:

1. **A label on a shared trunk cannot be tied to one arrow** (strong, measured). In a dev-flow chart, three arrows leave
   one box down a shared vertical trunk; their three labels stack beside that trunk, one of them a lane away from any of
   its own pixels. Two of the three are the same `kind`, so the frame colour does not separate them either. Colour can
   only help where kinds differ; placement is the real cause.
2. **A guard far from its decision** (strong, measured). In the `workflow` sample (56 elements, 51 relations) the `[no]`
   of "Findings?" sits mid-line about 450 px from its diamond, between two other long lines; the `[no]` of "Gate green?"
   sits on a 500 px drop that later joins another branch. The reader must trace the line back to learn which question
   it answers. Labels go on the middle of a piece of the route (`flow/labels.rs`), not at the source (moderate).
3. **On a phone the picture is scaled, not re-flowed** (strong, measured). At 420 px the `workflow` text is about 5 px
   tall: unreadable. Hover/focus highlighting does not help on touch (weak: not tested on a phone). Flow views do not
   `wrap` yet (`docs/format.md`).
4. **Decisions have one meaning only** (moderate, code read). A decision is an element tag `decision`; outcomes are
   relations with `guard`; `validate` asks for at least two outgoing arrows (`decision-outcomes`); `walk` picks the
   arrow whose guard equals or starts with the answer. There is no default (`else`), no order, no "several may hold",
   no "whichever happens first". The `choice` tag draws an empty merge diamond, although a UML choice is a branch.

## What the notations say

- **UML DecisionNode** (moderate, UML 2.5.1 as quoted by Sparx; OMG issue UMLR-740): any number of outgoing edges, each
  with a guard; at most one may use the predefined `else`, taken when no other guard accepts; guard order is
  undefined; an optional `decisionInput` behaviour gives the value the guards test. So UML is **not** binary only.
- **BPMN gateways** (moderate, Camunda and Visual Paradigm docs): exclusive (one path; default flow when no condition
  holds), inclusive (every true path, in parallel; no true path is an error unless a default exists; the join waits only
  for started paths), parallel (all paths, no condition), event-based (the first event to happen picks), complex
  (escape hatch). The default flow is drawn with a slash near its source (moderate; OMG BPMN21-398 is open on details).
- **DMN hit policies** (moderate, Camunda): unique, any, priority, first (table order wins), rule order, collect: the
  same "one vs first vs all" axis as gateways, in table form.
- **ISO 5807 flowcharts** (weak, standard not read): the decision symbol is the only one with several exits; practice
  allows more than two labelled exits.
- **Edge labels** (strong, Schulze, Wechselberg, von Hanxleden, Diagrams 2018, 48 participants; text checked): on-edge
  labels with a small direction arrow were ranked first; users read arrow direction faster and with fewer errors than
  with side placement; no measured cost to following edges. That on-edge labels also **tie label to line** most clearly
  is the authors' argument, not a measurement (moderate), and they warn it may not hold for multi-line labels.
  For transitions whose label is a condition, placing it in the **source layer** saves searching the picture.
  Kakoulis and Tollis: placement is NP-hard; the first rule is that the owner of a label is easy to identify.
- **WCAG 1.4.1** (strong): colour is never the only visual means; a pattern or text alongside is sufficient; numbers
  with a legend are the W3C's own example.

## Options

### (a) Tying a label to its line without colour

| Option | Idea | For | Against |
| --- | --- | --- | --- |
| A1 own segment | a label may sit only on a piece of route no other arrow shares; a guard on the first such piece after its decision | removes cause 1 and 2; cheap; works in any rasteriser | needs a short private stub after every fan-out (routing change) |
| A2 on-edge plate | the line runs into the label plate and out of it, with a small drawn chevron for the direction | best association measured (strong) | every golden changes; long multi-line labels weaken it (paper's own caveat) |
| A3 numbered key | a numbered disc on the line, the words in a key below the picture | always unambiguous; the HTML key is real text, readable on a phone | eye travel; only worth it for long labels or dense charts |
| A4 leader line | label in free space, a thin line to its arrow | frees crowded areas | adds lines to a picture whose problem is lines (not taken) |

### (b) Icons

| Option | Idea | For | Against |
| --- | --- | --- | --- |
| B1 own set | grow `crates/diagram/src/icons.rs` (16 x 16 stroked paths, in the theme colour) | already the repo's choice; no font; dark theme free | each icon drawn by hand |
| B2 vendored subset | copy a few dozen paths from Tabler (MIT) or Lucide (ISC, plus Feather MIT notice) into the same table | large, consistent stroke style; licences fit a public repo (moderate) | a licence file to keep; names follow theirs |
| B3 emoji | text characters in names or `icon:` | free, typed anywhere | look differs per platform; an empty box without an emoji font (repo comment, moderate); rasterisers need a colour font (weak) |
| B4 words only | no icons | nothing to maintain | the maintainer asked for more signs |

### (c) Decision kinds

| Option | YAML | For | Against |
| --- | --- | --- | --- |
| C1 default only | relation `default: true` | smallest; UML `else` and BPMN default | still no order or "several" |
| C2 `decision:` block | element `decision: {pick, on, cases}` + relation `default: true` | one place for the semantics; validates order and coverage | new names in format `0` |
| C3 more tags | `switch`, `inclusive`, `race` beside `decision` | fits the tag-to-shape table | tags are free words: a typo silently draws a step; no place for order |
| C4 decision table | DMN-like rows and a hit policy | exact for rules | a second language inside the model (not taken now) |

C2 shape, synthetic parcel depot:

```yaml
# elements/depot.size.yaml
id: depot.size
kind: component
name: Parcel size?
tags: [decision]
decision:
  pick: first          # one (default) | first | any | race
  on: weight and girth # what the guards test (UML decisionInput), drawn small under the name
  cases: [letter, small, large]   # optional; required for `first`: the order guards are tried
# relations/depot.size--then--depot.freight.yaml
id: depot.size--then--depot.freight
from: depot.size
to: depot.freight
default: true          # taken when no guard holds; drawn with a slash and "else" when it has no guard
```

`pick` meanings: `one` exactly one guard holds (UML decision, BPMN exclusive, DMN unique); `first` guards tried in
`cases` order (if / else-if, DMN first); `any` every true guard starts a path (BPMN inclusive); `race` the first event
to happen picks (BPMN event-based; guards name events). "All paths" stays the existing `fork` bar, not a decision.

Validation (new codes, never renamed): `decision-default` (more than one default, or a default out of a non-decision);
`decision-cases` (a case with no arrow, an arrow whose guard is not a case, `first` without `cases`); `decision-guard`
(an outcome with neither guard nor `default`; warning); `decision-pick` (a `decision:` block on an element without the
tag); `any` without a default is a warning (BPMN raises an error when none holds). `walk` takes the default when an
answer matches no guard; `any` walks every given answer; `race` takes one.

Drawing: the diamond keeps its shape; a short badge in words under it (`one of 3`, `first match`, `any of 3`,
`first to happen`) with a B1 glyph, because a glyph alone is "knowledge in the head". `first` prefixes each guard with
its number (`1 letter`). The default arrow gets a slash near its source. More than three outcomes leave the diamond
through one short comb, each drop carrying its own label (A1). Guards `yes` and `no` may get a drawn tick and cross.

### (d) Export rules

| Target | `one` | `first` | `any` | `race` | default | Loses |
| --- | --- | --- | --- | --- | --- | --- |
| Mermaid flowchart (exists) | `{}` with n `\|guard\|` edges | same, guards numbered `1. letter` | same, badge text in the node | same, badge text | edge text `else` | the semantics live only in words; no slash (moderate: Mermaid edges take free text; n-way edges not documented as limited) |
| Mermaid state (exists) | `<<choice>>` with n transitions | numbered guards | `<<fork>>` plus one `<<choice>>` per branch (expand) | `<<choice>>`, events as triggers | `[else]` | inclusive join waits for all, not for started paths |
| PlantUML activity (to build) | `switch` / `case` | `if` / `elseif` / `else` (exact) | `fork`, each branch `if (guard)` (expand) | `switch` with a note | `else` / last `case` | needs nested blocks; a chart with arbitrary loops falls back to the state syntax `<<choice>>` (weak, PlantUML docs read for activity only) |
| LikeC4 (exists, box views) | element with tag `decision`; guard in the relation title | same | same | same | title `else` | all decision meaning |
| Structurizr DSL / D2 (not built) | D2 `shape: diamond` with labelled connections; Structurizr element with a tag, guards in the description, `first` order as dynamic-view numbers | | | | text | no branching construct in Structurizr (moderate) |

Rule for every target: never drop an outcome; when the target lacks the meaning, keep it in the edge or node text and
list it in the export's header comment, as `export diagram` already does for dropped relations.

## Recommendation

1. Labels: **A1 own segment** for every label, guards at the source end; then **A2 on-edge plates** with a chevron;
   **A3 numbered key** as the fallback when a label finds no own segment or is longer than two lines, and in the HTML
   page as real text for phones. Kind colour stays a second sign.
2. Icons: **B1**, drawn icons for decision badges and yes/no first; **B2** (Tabler, MIT) only when a model asks for an
   icon the set lacks. Emoji in `icon:` map to a drawn icon when one exists (as `svg.rs` does for boxes), else a
   `validate` warning.
3. Decisions: **C2**, built as C1 (`default`) first. Default `pick: one`.
4. Exports: the table above; PlantUML is a new exporter, its own item.

Risks: the names `decision`, `pick`, `one first any race`, `on`, `cases`, `default` are hard to undo once models use
them (format `0` allows it, but every model must move). A1 and A2 change every flow golden file at once: land them as
behaviour commits each with one reason. `any` needs an inclusive join in `walk` and in exports that lack one. On-edge
plates over long guards may cost width. The `choice` tag meaning (merge vs UML branch) should be settled in C2's slice.

## Studied and not taken

Leader lines (A4: more lines); emoji as the default icon source (B3: platform and rasteriser differences); separate
gateway tags (C3: free words, no order); DMN tables inside a decision (C4: a second language; a later `table` view if
asked); BPMN glyphs alone (X, O, +, pentagon) without words: unknown to most readers; colour-only tying (WCAG 1.4.1).

## Build steps (labels first)

1. **Own segment.** Done when: a synthetic depot chart with three arrows down one trunk gives each label a rectangle
   touching only its own arrow's unshared piece (unit test); a new audit count "labels on a shared piece" is 0 for every
   sample; goldens updated in one behaviour commit; CHANGELOG entry.
2. **Guards at the source.** Done when: for every outcome of a decision in the samples, the label's distance to its
   diamond, counted along the line, is at most 105 units (test over `workflow` and `retire`). Built 2026-12-07; the first
   plan said one layer gap (30 units), which the text of a label does not fit into.
3. **On-edge plates with chevron.** Done when: the line enters and leaves each plate (test on the path geometry); the
   chevron points to the arrow head in all four directions (four tests); "labels on other lines" stays 0. Built
   2026-12-07 (`flow/seat.rs`); a label without room got its number in step 4.
4. **Numbered key.** Done when: a label over two lines or without an own piece is drawn as a numbered disc and listed
   under the legend (SVG test); `--format html` shows the key as an HTML list (test); numbers are stable across runs.
   Built 2026-12-18 in the SVG (the disc is a small on-line plate with the chevron); the HTML list is not built.
5. **`default: true`.** Done when: `decision-default` fires for two defaults and for a default out of a step (tests);
   the default arrow has a slash and `else` (golden); `walk` takes it for an unmatched answer (test); Mermaid writes
   `else` (golden); `docs/format.md` updated.
6. **`decision:` block.** Done when: each `decision-*` code has a failing fixture; badges draw for all four picks
   (golden); `first` numbers guards in `cases` order; `walk` handles `any` and `race` (tests); schema regenerated.
7. **Decision icons.** Done when: four badge glyphs and tick/cross are in `icons.rs` and pass its tests; an emoji
   `icon:` without a drawn match gives a warning.
8. **Exports.** Done when: Mermaid flowchart and state goldens cover each pick and the default; a header comment lists
   every meaning a target lost. PlantUML exporter filed as its own item.

## Sources (read 2026-12-07)

- Schulze, Wechselberg, von Hanxleden, "Edge Label Placement in Layered Graph Drawing", Diagrams 2018:
  <https://rtsys.informatik.uni-kiel.de/~biblio/downloads/papers/diagrams18cds.pdf>
- Kakoulis, Tollis, "On the Edge Label Placement Problem", GD 1996: <https://rd.springer.com/content/pdf/10.1007/3-540-62495-3_52.pdf> (abstract via search)
- UML 2.5.1 decision node as quoted by Sparx: <https://sparxsystems.com/enterprise_architect_user_guide/17.1/decision.html>;
  OMG issue <https://issues.omg.org/issues/UMLR-740>
- BPMN: <https://docs.camunda.org/manual/7.16/reference/bpmn20/gateways/sequence-flow>,
  <https://docs.camunda.org/manual/7.22/reference/bpmn20/gateways/inclusive-gateway/>,
  <https://visual-paradigm.com/guide/bpmn/bpmn-gateway-types>, <https://issues.omg.org/issues/BPMN21-398>
- DMN hit policies: <https://docs.camunda.org/manual/7.22/reference/dmn/decision-table/hit-policy>
- ISO 5807 entry: <https://www.iso.org/standard/11955.html> (text not read)
- WCAG 2.2 Understanding 1.4.1: <https://www.w3.org/WAI/WCAG22/Understanding/use-of-color.html>
- PlantUML activity: <https://plantuml.com/activity-diagram-beta>; Mermaid flowchart: <https://mermaid.js.org/syntax/flowchart.html>
- D2: <https://d2lang.com/tour/shapes>, <https://d2lang.com/tour/connections>; Structurizr DSL:
  <https://docs.structurizr.com/dsl/language>
- Icon licences: <https://lucide.dev/license>, Tabler and Phosphor (MIT) via search summaries
