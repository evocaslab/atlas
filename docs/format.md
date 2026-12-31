# Atlas format `atlas/0` and the `evocaslab-atlas` CLI

Status: implemented in `crates/atlas`. Design and
reasoning: HQ's internal note architecture-workbench; prior art and the first format draft:
HQ's internal note architecture-workbench-prior-art. The format is `0`: it may
still change.

## Layout of a workspace

```text
atlas.yaml                       manifest: format, workspace, sources, imports, exports
elements/<id>.yaml               one element (a box)
relations/<from>--<verb>--<to>.yaml   one relation (an arrow)
views/<id>.yaml                  one view (a query over the model)
layout/<view-id>.yaml            positions of one view (coordinates only)
```

Ids use only `a-z 0-9 . -`; the file name is the id. Every struct denies unknown keys, so a typo is an error naming the
file. Samples: `docs/research/architecture-workbench-samples/` (`hq` and other apps); copies are the test
fixtures in `crates/atlas/tests/samples/`.

- Element: `id`, `kind` (`system`, `container`, `component`, `person`, `external-system`, `store`), `name`, optional
  `parent`, `tech`, `tags`, `sources`, `links`, `description`.
- A step with a time budget (a gate tier): `limit` and `took` (times such as `15s`, `3m`, `1h30m`) and `effect` (a few
  words). Flow and box views draw them as rows under the name, so keep `name` short; a `took` over its `limit` is marked
  on the box. A value the step does not have gets no row.
- Flow views: a label that finds no free stretch of its line is drawn as a number on the line, and the words are listed
  by number in a key below the picture. Where not even the number fits on the line (for example a line that only has
  room inside a composite state's frame), the words stay beside it.
- Source tag: `{kind, ref}` with kind `repo`, `crate`, `folder`, `file`, `systemd-unit`, `compose-service`, `table`,
  `symbol`.
- Relation: `id`, `from`, `to`, optional `label`, `tech`, `async`, `kind`, `guard`, `action`, `default`. An end may be `alias:id` of an import.
- `kind` is one free word for what sort of relation it is (`change`, `feedback`). Flowchart views (`style: flow`, state
  and activity pictures) give each kind a colour and a line pattern on the arrow, the head and the label's frame, and
  name it in the legend (`legend: true`); colour is never the only sign. Line patterns go in the order of the kind names; six
  patterns repeat after that. An `async: true` arrow stays dashed. Box views ignore `kind`.
- Box views (no `style: flow`) colour a line two ways: `color: "#RRGGBB"` on the relation, or a `kind` that says how it
  went (`pass` is green, `blocked` red, `retry` orange; the view's `kind-tones` sets it as below). `color` wins over
  `kind`, and other kinds keep the line's usual colour. A line coloured by its `kind` also takes a pattern, so colour
  is never the only sign (good solid, bad dashed, warning dotted; an `async` line stays dotted), and the key names each
  such kind beside a sample of its line. An explicit `color` changes no pattern and adds no key line. The label's frame,
  the start dot and the head take the line's colour, so a label reads as part of its own line. A `color` that is not `#RRGGBB`
  is the warning `relation-color`.
- In box views a relation's `description` is the hover text of its line (in the SVG and the HTML page); the drawn
  `label` stays short. `description-labels` gives it in other languages. Flow and state views ignore it.
- A flow view's `kind-tones` says what a kind means: `{deploy: good, rollback: bad, wait: warning, change: neutral}`.
  `good` is green, `bad` red, `warning` orange. Without it a kind named `pass`, `passed`, `ok`, `success`,
  `approved`, `accepted`, `good` or `green` is good; `fail`, `failed`, `failure`, `refused`, `rejected`, `denied`,
  `error`, `blocked`, `bad` or `red` is bad; `warning`, `warn`, `retry`, `rework`, `timeout` or `risk` is a warning.
  Every other kind takes blue, purple, magenta or slate, in the order of the names, never one of these three. The line pattern and the legend name each kind as
  before. A kind in `kind-tones` that no arrow has is the warning `kind-tone`.
  Relations between the same two ends that merge into one arrow and differ in kind give a plain arrow, with each kind
  named after its label line.
- `default: true` marks the outcome of a decision that is taken when no guard holds (if / else, the `default` case of
  a switch). Flowchart views draw a slash across the arrow near its start, where no other arrow shares the line, and write `[else]` when it has no `guard`; the
  Mermaid and LikeC4 exports write the same text (the slash is lost there), and `walk` takes it for an answer that matches no
  guard. One per decision, only out of an element tagged `decision` (finding `decision-default`). A decision may have
  any number of outcomes, each an arrow with its own `guard`.
- `decision:` on an element tagged `decision`: `pick` (`one`, the default: exactly one guard holds; `first`: the guards
  are tried in the order of `cases`, like if / else if; `any`: every guard that holds starts a path; `race`: the first
  event to happen picks), `on` (what the guards test, in a few words) and `cases` (the guards in order; required for
  `first`; each is the `guard` of one outcome arrow). A flow view writes `on ...` and `one of 3`, `first match of 3`
  and so on small under the question (and in the tooltip), and numbers the guards of a `first` decision
  (`[1. letter]`). Findings:
  `decision-pick` (a block on a non-decision), `decision-cases` (`first` without `cases`, a case with no arrow, a
  guard outside `cases`), `decision-guard` (an outcome with neither `guard` nor `default: true`; warning), and
  `decision-default` for `any` without a default (warning). `walk` starts a path for every answer of an `any`
  decision (`size=letter,small`; none matching takes `else`) and follows the one answered outcome of a `race`.
- View: `id`, `title`, `include`, `exclude`, optional `direction` (`LR RL TB BT`; flowchart and state views), optional
  `wrap` (see "Long chains" below), optional `covers`.
- Icons: an element's `icon` puts a small drawing in its box: the name of a drawn icon (`check`, `cross`, `pencil`,
  `upload`, `merge`, `tag`, `clock`, `gear`, `database`, `person`, ... ; the finding `icon` lists them all) or an emoji
  that has one. In a flow view a `decision` shows `question` unless it names another; `icon: none` draws nothing. The
  Mermaid export has no icons.
- Swimlanes (flow views): an element's `lane` names its lane. Lanes are ordered as the flow runs: by their earliest step,
  counted along the longest path from the `initial` nodes (an arrow that closes a loop does not count; a source nothing
  leads to, such as a timer, stands right before the step it feeds). A view's `lane-order: [Plan, Commit, Land]` states the order instead (lanes not listed follow; a
  name no lane has is the finding `lane-order`). `lane-title: Stage` (with `lane-title-labels`) says what the lanes are:
  a heading over them and their name in the legend. `lane-icons: {Commit: pencil, Land: merge}` puts a drawn icon (see
  Icons) before a lane's heading; a lane that is an element shows its `icon`. An unknown lane is the finding
  `lane-order`, an unknown icon the finding `icon`.
- `covers` (added in `atlas/0` by the implementation): `[{kind, match}]`, a name pattern with `*`. Every code thing of
  that kind matching the pattern needs an element with a source tag for it (the reverse drift check). For `crate`, the
  code things are the Cargo workspace members and the folders of `crates/`, without what `[workspace] exclude` names.
- Stale dependencies: a relation `<from>--depends-on--<to>` whose two elements both carry `crate` tags must still be a
  Cargo dependency (normal, dev, build or target, renamed ones too), else the error `stale-dependency`. Use another
  verb for a link Cargo does not know. Not checked when the two elements share a crate, or when both also carry
  `compose-service` tags (the relation can come from Compose).

View predicates (one string per list entry; the view is the union of `include` minus the union of `exclude`):
`parent = <id>`, `kind = <kind>`, `tag = <tag>`, `neighbours(<predicate>)` (linked to a match, without the matches),
`depends-on(<id>)` (everything reachable through relations, without the id).

## Timeline

A view with `style: timeline` shows one example run, not the structure. It takes `steps` instead of `include`:

```yaml
id: one-change
title: One change, from commit to nightly
style: timeline
steps:
  - {element: flow.commit, took: 28s, limit: 15s, note: median of a week}
  - {element: flow.release, limit: 30m}
```

Without actors, each step is a row with the element's name, `took` (left out: "not measured"), `limit` (left out: "no limit") and an
optional `note`. Times read `45s`, `3m`, `2h` or `1h30m`. The scale is logarithmic; a step over its limit says `OVER by
...` and its bar is hatched. `--format html` wraps the SVG in a page; the fixed words are English only.

Give any step an `actor` label to draw a lane per actor in order of first appearance.
For example, the [dev-flow view](architecture/dev-flow/views/timeline.yaml) uses two lanes.

```yaml
steps:
  - {element: flow.commit, actor: Local hooks, took: 10s}
  - {element: flow.check, actor: CI, took: 40s}
  - {element: flow.release, actor: CI}
```

Steps run sequentially from left to right. The axis shows elapsed time at each boundary.
Short bars have a minimum width for readability. A missing duration shows as `?` and leaves subsequent
elapsed times unknown. Missing or blank actors share the Unassigned lane. The numbered list below
the lanes gives element names, limits, verdicts and notes.

## Long chains

A box view puts every step of a chain in its own column, so ten steps are a few thousand pixels wide. `wrap` cuts the
picture into rows:

- `wrap: 4`: four columns per row;
- `wrap: "16:9"`: as many per row as brings the picture closest to that width and height (`"9:16"` for a phone);
- `wrap: none`: one row (the default).

`evocaslab-atlas render <view> [dir] --wrap <same values>` overrides the view, so one model renders for a slide and
for a phone. A line over a row break goes down a lane on the right, back under the row and into the next row from the
left. A box nothing points to sits in the column before the first box it feeds. A container that spans two rows has one
frame in each. `export diagram` carries a number, not a shape.

A flowchart or state view wraps too. A row holds up to that many steps and ends where exactly one arrow goes on to the
next step; that arrow runs around to the start of the next row. Rows stack for `direction: lr` and stand side by side
for `tb`. A view with lanes, or with no such place, is drawn in one row and `render` says so. `render` draws a box view left to right whatever
its `direction` says (the Mermaid export reads it), so `validate` warns about any other than `LR`.

## What each format keeps

| Meaning | `render` (SVG, HTML) | Mermaid flowchart | Mermaid state | LikeC4 (and box views in Mermaid) |
| --- | --- | --- | --- | --- |
| Outcomes and guards | arrows with labels | same | same | labels on plain arrows |
| Default outcome | slash and `[else]` | `[else]`, no slash | `[else]`, no slash | `[else]`, no slash |
| `pick` and `on` | under the question and in the tooltip | inside the diamond | lost (a `<<choice>>` holds no text) | lost |
| `first` order | numbered guards | numbered guards | numbered guards | numbered guards |
| Decision shape and icon | diamond, icon | diamond, no icon | choice, no icon | lost: an ordinary element |
| Arrow `kind` colours | colour and legend | classes | lost or named in the label | lost |

No export expands one block into several: a target that cannot say something drops it, as listed. `export diagram`
is the box view's own file format and carries no decision meaning.

`export plantuml` writes a flow or state view as a PlantUML state diagram (not an activity diagram, which cannot hold
every graph): a swimlane is a composite state, a decision with several outcomes is one state for the question and
`pick`/`on` followed by a `<<choice>>` point, guards are written as arrow labels, and icons and colours are dropped. A
box view becomes nested boxes and arrows.

## Several pictures on one page

`evocaslab-atlas render <view> [dir] --format svg --id-prefix [prefix]` marks the picture for a document that holds
several. These marks are the embedding contract; without the flag the output has none of them.

| Mark | Where | Meaning |
| --- | --- | --- |
| `data-atlas="<view>"` | the root `<svg>` | the view drawn |
| `id="<prefix>-title"`, `id="<prefix>-desc"` | a box view's title and description | every `id` starts with the prefix (the view id when none is given; ASCII letters, digits, `_`, `.`, `-`) |
| `id="<prefix>/<element id>"` | each box and frame | the target of an in-page link; a frame drawn once per row has it on the first |
| `data-atlas-tags="<tag> <tag>"` | a box or frame | the element's `tags`, for the page's own CSS or script; absent when it has none |
| an `a` element with the `ref` as its address | around the content of a box, with `--links <kind>` | the element's first link of that kind; such a box is no button, and the root's role is `group` |
| `data-atlas-view="<view>"` | a box or frame | another view includes `parent = <element id>`: it shows the inside (the first view id when several do) |

Give each picture on a page its own prefix: the same view twice needs two.

`--links page` makes a box a link when its element says `links: [{kind: page, ref: guide.html}]`; an element without
that kind stays a plain box. One kind per language (`page-en`, `page-uk`) with `--lang` gives each language its own
pages. A `ref` that is neither relative nor `http`, `https` or `mailto` is refused.

A page with a light and dark switch of its own draws flowcharts with `--theme light` and sets the colours by class in
its stylesheet: `f-step`, `f-terminal`, `f-state` (fill and stroke), `f-ink` (text), `f-arrow` (stroke), `f-head` and
`f-bg` (fill).

For hover, pin and play, add `--interactive`. The page may keep each picture's own `<style>` and `<script>`, or remove
them and write one copy of `interactive::STYLE` and, after the pictures, of `interactive::PAGE_SCRIPT` (crate
`evocaslab-atlas-diagram`): it starts every `svg[data-atlas]` not started yet, each on its own. The other `<style>`
element of a picture holds its dark colours; keep it. Styles inside inline SVG apply to the whole page, so draw all
pictures of a page with the same `--theme`.

## Strict YAML

Atlas files are read with `evocaslab_atlas_diagram::yaml::from_str_strict` (serde-saphyr; reasoning in
`docs/research/data-file-formats.md` on main, 8ae1130): only `true` and `false` are booleans
(`strict_booleans`), unquoted values that read as numbers or booleans are refused where text is expected (`no_schema`),
duplicate keys and merge keys (`<<`) are errors, anchors and aliases are refused (`max_aliases` and `max_anchors` 0),
and a file holds one document (`max_documents` 1). Ids that YAML 1.1 reads as a boolean or null (`y n yes no on off
true false null nil none`) are refused even when quoted. `crates/atlas/tests/atlas.rs` holds a failing fixture for each
rule. Compose and `infra/services.yaml` files that `check-tags` reads keep the lenient `from_str`.

## Commands

| Command | What it does |
| --- | --- |
| `evocaslab-atlas check [dir] [--strict] [--json] [--repo-root p] [--services f]` | the drift hook in one command: `validate`, `check-tags` and the cross-context drift check (every undeclared coupling is an error); one exit code, so one hook line in any repo |
| `evocaslab-atlas init [repo] [-o dir] [--name n] [--force]` | drafts a first model of a repo (see "Draft a first model"); writes `<repo>/docs/atlas` with `draft: true` |
| `evocaslab-atlas query depends-on\|used-by\|impact <id> [dir] [--json]` | what `<id>` reaches through relations, what reaches it, or what a change to it (and its children) can break; transitive, sorted by id, `id (kind, name)` per line |
| `evocaslab-atlas summary <view> [dir]` | a short text for one view: title, members with kind, tech and parent, and the relations among them; read it before changing the code a view covers |
| `evocaslab-atlas diff <rev-a> <rev-b> [dir] [--json] [--render <out-dir>]` | added, removed and changed elements, relations and views between two git revisions of the workspace folder (blobs read from git, no checkout); `changed views` are the views whose definition, members or relations differ; `--render` writes only those, from `rev-b`, as `<out-dir>/<view>.svg` |
| `evocaslab-atlas validate [dir] [--strict] [--json]` | ids, file names, duplicates, references, parent cycles, relation id shape, view predicates, layouts, import aliases, exports |
| `evocaslab-atlas check-tags [dir] [--strict] [--json] [--repo-root p] [--services f]` | resolves source tags against the real repo; warns for code a view `covers` that has no element |
| `evocaslab-atlas render <view> [dir] [--format svg\|html] [--wrap n\|W:H\|none] [--id-prefix [p] [--links kind]] [-o file]` | one view drawn as SVG or the interactive page; `--wrap` cuts a long chain into rows (see "Long chains"); `--help` lists the rest |
| `evocaslab-atlas export mermaid [dir] [--view id]` | one flowchart per view (the repo's colour classes) |
| `evocaslab-atlas export plantuml [dir] [--view id]` | one `@startuml` block per view |
| `evocaslab-atlas export likec4 [dir] [--view id]` | one `.c4` file: specification, model, relations, views |
| `evocaslab-atlas export diagram <view> [dir] [-o file]` | one view as a diagram model YAML (render it with `evocaslab-atlas-diagram render`) |
| `evocaslab-atlas agent-help` | plain text for an agent: the commands, flags, exit codes and the `--json` contract |

The default `dir` is `docs/atlas`. Exit codes: 0 clean, 1 errors (or warnings with `--strict`, or another failure), 2
bad arguments or could not check: `atlas.yaml`, a `--repo-root`, `--services` or `--page` file or the `init` repo is
missing or unreadable (an `atlas.yaml` that reads but is not valid is a finding, 1; `diff` reads git revisions and
exits 1 when it cannot). Export refuses to run while `validate` has errors. Every message names the file and the
fix. Just recipe: `just atlas-validate [dir]`; the default is the library sample in `crates/atlas/tests/samples/library`.

Tag checks: `repo` (a manifest source, else the `repo-registry` lookup below), `crate` (`crates/<name>`), `folder`, `file`
(`~/` expands to `$HOME`), `systemd-unit` (`units[].name` in `infra/services.yaml`), `compose-service` (compose files up
to three levels deep). `table` and `symbol` are counted as not checkable yet. Each `paths:` entry of an element must
exist, and one with `*` must match a file, else `dangling-path`. `**/` needs at least one subfolder, and files in
skipped folders do not count.

`repo-registry` in `atlas.yaml` says where a `repo` tag that no manifest `sources` entry names is looked up: a list of
paths relative to the repo root. A folder matches when it holds a subfolder `<ref>` (a checkout such as
`repos/owner/name`) or one of its files names the repo; a file matches when it names the repo. "Names" means a line
ending in `/<ref>` or containing `/<ref>.git` (a clone URL). Unset, the list is `[repos, registry/shared]`; `[]` checks
the manifest sources only.

```yaml
repo-registry: [checkouts, docs/repos.txt]
```

## Findings as JSON

`validate`, `check-tags` and `check` take `--json`: one object and a newline on stdout, nothing on stderr, the same exit
code as text mode. The command is `evocaslab-atlas validate [dir] [--strict] [--json]`; the object holds:

| Key | Value |
| --- | --- |
| `schema_version` | `1` |
| `command` | `validate`, `check-tags` or `check` |
| `ok` | `false` exactly when the exit code is not 0 |
| `workspace` | the name from `atlas.yaml`; `null` when that file is unreadable |
| `summary` | `errors`, `warnings`, `notes` (counts) |
| `diagnostics` | a list of `severity`, `code`, `file`, `line`, `message`, `fix` |

`code` is a stable rule name such as `unknown-reference` or `dangling-source` (a code is never renamed or reused; the
list is `Code` in `crates/atlas/src/load.rs`). `line` is `null` unless the rule knows it (YAML parse errors). `message`
is the text mode's message; `fix` is the rule's general remedy. A missing, unreadable (exit 2) or invalid (exit 1)
`atlas.yaml` is one diagnostic with code `manifest-unreadable`. A `--repo-root` or `--services` that cannot be read
exits 2 with a message on stderr and no object.

## Agent queries and diff

Short answers an agent reads before it changes code; they need a model that passes `validate`.

JSON contract: a `--json` output is one object and a newline on stdout (messages go to stderr), and every object has
`schema_version` (an integer, now `1`). An added key keeps the version; a removed or renamed key raises it.
`evocaslab-atlas agent-help` prints this contract with the commands and exit codes.

- `evocaslab-atlas query <depends-on|used-by|impact> <id> [dir] [--json]`: `depends-on` follows relations out of `<id>`, `used-by`
  follows them into it, `impact` is everything that reaches `<id>` or any of its children (the subtree itself left out).
  All are transitive and sorted by id; text prints `id (kind, name)` per line, `--json` an object with `question`, `id` and
  `found` (a list of `id`, `kind`, `name`, `tech`). An unknown id is an error that lists some ids that exist.
- `evocaslab-atlas summary <view> [dir]`: title, members (kind, tech, parent) and the relations among them for one view.
- `evocaslab-atlas diff <rev-a> <rev-b> [dir] [--json] [--render <out-dir>]`: compares the workspace folder at two git revisions,
  reading blobs from git (no checkout), and lists added, removed and changed elements, relations and views. A view is
  changed when its definition, its members or their relations differ. `--render` writes only the changed views, from
  `rev-b`, as `<out-dir>/<view>.svg`, for a landing note or PR description.

## Drift check (`evocaslab-atlas check`)

`evocaslab-atlas check [dir]` runs three checks with one exit code, so a repo needs one hook line (and, if it wants, one CI job):
`validate` (the model), `check-tags` (every source tag points at something real; the repo root is the nearest parent
with a `.git`, or `--repo-root`) and the cross-context drift check (code that refers from one context to another with no
relation; it finds nothing in a model without `context` elements). Errors and warnings go to stderr, one summary line to
stdout; exit 0 clean, 1 on any error (`--strict`: warnings too), 2 when it could not check (a missing or unreadable
`atlas.yaml`, `--repo-root` or `--services`).

```yaml
repos:
  - repo: local
    hooks:
      - id: atlas-check
        name: evocaslab-atlas check (model, tags, drift)
        entry: evocaslab-atlas check docs/atlas
        language: system
        files: ^(docs/atlas/|crates/|src/|Cargo\.(toml|lock)$|(docker-)?compose[^/]*\.ya?ml$)
        pass_filenames: false
```

CI: `cargo install --locked --git https://github.com/evocaslab/atlas evocaslab-atlas`, then
`evocaslab-atlas check docs/atlas --strict`.

## Draft a first model (`evocaslab-atlas init`)

`evocaslab-atlas init [repo] [-o dir] [--name n] [--force]` reads a repo and writes a first model to `<repo>/docs/atlas` (or `-o`):

- **Cargo workspace:** `[workspace] members` of the root `Cargo.toml` (`dir/*` expands to folders with a `Cargo.toml`; a
  root `[package]` is a member too). A member with `src/main.rs` or `src/bin` is a `container`, others are `component`s;
  tag `{kind: crate, ref: <dir>}`. A dependency named like another member is a `depends-on` relation. `.route("/path"`
  calls in a crate's `src` are listed in its description.
- **Compose files** (`compose.*`, `docker-compose.*`, up to three folders deep): each service is an element tagged
  `{kind: compose-service}`; the image is the `tech`, and postgres, mysql, mariadb, redis, mongo, sqlite, rabbitmq or
  memcached images make it a `store`. `depends_on` (list or map) gives `depends-on` relations.
- **SQL:** `CREATE TABLE` statements in `.sql` files (four folders deep) become `store` elements tagged
  `{kind: table}` and `{kind: file}`.
- **SQLAlchemy models:** `__tablename__ = "x"` or `table_name("app", "x")` (read as `app_x`) in `.py` files (six folders
  deep) become `store` elements (tech `SQLAlchemy table`); other expressions are skipped. A table found in SQL and in a
  model is one element.
- One `system` element (the workspace name) holds them all, and a view `overview` shows its children. With crates
  in the draft, that view says `covers: [{kind: crate, match: "*"}]`, so `check` reports a crate added later.

The manifest gets `draft: true`: `render` ignores it and `validate` reports a note (never a failure, even with
`--strict`) until a human checks names, kinds and relations and removes the flag. Output is sorted and holds no time or
machine path, so two runs write the same files. It refuses to write when the folder already has an `atlas.yaml`;
`--force` empties `elements/`, `relations/` and `views/` first (`layout/` stays). It fails with "nothing to draft" when
it finds no member, service or table. It is a heuristic (it reads text, not types): other frameworks' routes, other ORMs
and dependencies through workspace inheritance are not read.

## Diagram export

`evocaslab-atlas export diagram <view>` writes a model that `evocaslab-atlas-diagram validate` accepts (a test loads every sample view with
its loader and renders it). Mapping:

- A member that has members inside it becomes a `groups:` frame (nested by `parent`); relations that end at it are not
  drawn (listed in a header comment and on stderr), because diagram edges join boxes.
- Boxes: `store` is a `datum` (`kinds:` shape database), a `person` or `external-system` that only receives is an
  `operation` consumer (shape actor), everything else a `program` (shape component); people and externals carry an
  icon, every box carries its atlas kind and tags as `tags:`, and tech and source tags go to `detail:`.
- Column role from the relations: no incoming relation is a collector, a sink person or external system a consumer,
  the rest outputs. A collector store says `unknown: true` (the source rule); the diagram's `kind: source` is not used
  because its sources cannot be the end of an edge.
- Relation: an edge with `label [tech]`; `async: true` is `style: dotted`.
- The layout sidecar is not mapped: atlas `x`/`y` are absolute, `pos: {dx, dy}` is a grid offset from the automatic
  place (24 px steps, at most 480).

Known fit problem: the Columns layout is built for data flow, not containment.

## Not done

- No gate hook runs atlas yet; only the recipes do. `file` tags under `~/` resolve only on the machine that has the file.
- The LikeC4 export was not opened in LikeC4; golden files in `crates/atlas/tests/golden/` pin its text.
- Package imports and exports are validated for shape only (no fetching, no version check).
