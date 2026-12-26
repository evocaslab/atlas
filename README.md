<picture>
  <source media="(prefers-color-scheme: dark)" srcset="branding/generated/banner-dark.svg">
  <img alt="atlas" src="branding/generated/banner.svg" width="96">
</picture>

# atlas

atlas keeps a repo's architecture as YAML files next to the code, checks them against the code and draws diagrams,
for teams that develop with AI agents.

Status: experimental. First release [v0.1.0](https://github.com/evocaslab/atlas/releases/tag/v0.1.0); the format is
`atlas/0` and may still change, and the crates are not published to a registry.

- **What.** A text model of elements and relations (format `atlas/0`), validated against the real repo and exported to
  diagrams (SVG, one-file HTML, Mermaid, LikeC4).
- **Why.** An agent reads the model before it changes the code, and a check is meant to fail when the model and the
  code drift apart (not wired into a gate yet; see [docs/format.md](docs/format.md#not-done)).
- **Docs.** <https://docs.evocaslab.com/atlas/>: install, a first run with real output, tasks and the CLI reference
  (built from `docs/` by `just docs-site`).
- **How.** `cargo install --locked --git https://github.com/evocaslab/atlas evocaslab-atlas`, then
  `evocaslab-atlas validate docs/atlas`.

The code is in `crates/`: `crates/atlas` (the CLI and library),
`crates/diagram` (the diagram model, layout and renderer) and `crates/diagram-wasm` (the layout engine for the
interactive page) ([extraction plan](docs/extraction.md)). Name: `atlas`, for now (R-2611251529-8a7d; the
maintainer may still rename it). Public package names carry the umbrella prefix:
`evocaslab-atlas` on crates.io and PyPI, `@evocaslab/atlas` on npm. The binary (command) is `evocaslab-atlas`
(R-2611251919-6aa1; it avoids Ariga's `atlas` CLI); it is one value in [branding/brand.config.json](branding/brand.config.json).
The mark is
chosen (`branding/`). The history before 2026-11-25 is kept in a private archive repo.

## Quick start

Install the CLI (needs Rust), then draft a model of your repo and check it. Run the last two commands in your repo's
root; they use `docs/atlas`. `init` drafts from Cargo workspace members, compose services and `CREATE TABLE`
statements; a repo with none of these needs a model written by hand ([format](docs/format.md)).

```bash
cargo install --locked --git https://github.com/evocaslab/atlas evocaslab-atlas
evocaslab-atlas init
evocaslab-atlas validate
```

| Goal | Command | Needs |
| --- | --- | --- |
| Read the format and the CLI | [docs/format.md](docs/format.md) | nothing |
| Install the CLI | `cargo install --locked --git https://github.com/evocaslab/atlas evocaslab-atlas` | Rust (`cargo`) |
| Validate the sample model | `just atlas-validate` (or `cargo run -p evocaslab-atlas -- validate crates/atlas/tests/samples/library`) | `cargo` |
| Validate your repo's model | `evocaslab-atlas validate docs/atlas` | the CLI |
| Draw the [dev-flow timeline](docs/architecture/dev-flow/timeline.svg) | `evocaslab-atlas render timeline docs/architecture/dev-flow --format svg -o docs/architecture/dev-flow/timeline.svg` | the CLI |
| Draw a view as SVG or one-file HTML | `evocaslab-atlas render <view> docs/atlas -o view.html` (a long chain: `--wrap 16:9` for a slide, `--wrap 9:16` for a phone; several on one page: `--format svg --id-prefix`, boxes as links: `--links <kind>`) | the CLI |
| Build the [docs site](https://docs.evocaslab.com/atlas/) into `_site/` (`just docs-site-check` fails on a script, inline style or broken link) | `just docs-site` | `uv` |
| Check this repo (the gate: prek hooks on all files) | `just q-check` | `just`, `prek`, `uv`, `cargo` |
| Check a rendered page's accessibility without a browser (language, headings, ids, names of controls) | `scripts/page_a11y.py view.html` | `uv` |
| Tag a release (`push` publishes it) | `just release <version> [push]` | `just`, `git`, the gate's tools |
| Rebuild the page's layout engine after a change in `crates/diagram-wasm` | `just wasm-build` | `wasm-opt` (binaryen) |

+ [Words: model vs renderer](docs/boundaries.md): what each shared word means in each context.
+ [Format](docs/format.md): the `atlas/0` model and the CLI (`validate`, `check-tags`, `check`, `init`, `query`, `summary`, `diff`, `render`, `export mermaid|plantuml|likec4|diagram`, `agent-help`).
+ [Architecture](docs/architecture.md) and [user stories](docs/user-stories.md): the parts and who uses them.
+ [Branding](branding/README.md): node-map mark, animated mark, colours, type; [brand book](docs/brand.md) and [brand.yaml](branding/brand.yaml).
+ [Contributing](CONTRIBUTING.md) and [security policy](SECURITY.md). CI runs the gate on every pull request:
  [![check](https://github.com/evocaslab/atlas/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/evocaslab/atlas/actions/workflows/check.yml).

The `diagrams` hook regenerates the [timeline](docs/architecture/dev-flow/views/timeline.yaml) SVG when the
model changes; after a renderer change, `cargo test` fails until you run the command above. Stage the
refreshed SVG with the change. Its example times are illustrative.
See [actor lanes and durations](docs/format.md#timeline).
The tier boxes of the dev-flow view come from the elements' `limit`, `took` and `effect`
([format](docs/format.md#layout-of-a-workspace)).

## Check a model in GitHub Actions

The repo is also a composite action: it downloads the release binary, verifies its build attestation and runs
`evocaslab-atlas check`, with no Rust build. Pin it by commit SHA; the job needs only `contents: read`.

```yaml
- uses: actions/checkout@<commit SHA of a checkout release>
- uses: evocaslab/atlas@<commit SHA of a release tag>
  with:
    workspace: docs/atlas # the default
```

Inputs: `workspace`; `strict` (`"true"` fails on warnings too); `version` (a release tag such as `v0.2.0`; empty means
the version of the pinned commit, never `latest`). Releases up to v0.2.0 were tagged before `action.yml` existed, so
pin a later commit and set `version` until the next release.

## Use with AI agents

The repo ships one agent skill, [skills/atlas/SKILL.md](skills/atlas/SKILL.md): how an agent reads the model before a
change and updates it with the change. It runs no scripts and fetches nothing. Copy the `skills/atlas` folder into your
agent's skills directory (for Claude Code, `.claude/skills/`) to use it. This repo's own rules for agents are in
[AGENTS.md](AGENTS.md).

`evocaslab-atlas agent-help` prints the commands, flags, exit codes and the JSON contract as plain text. Every `--json`
output (`query`, `diff`, `validate`, `check-tags`, `check`) is one object with a `schema_version` key (now `1`; a removed
or renamed key raises it). The three checks list their findings in it as `diagnostics`
([format](docs/format.md#findings-as-json)).

## Needs

Generated from `needs.yaml` (`needs render`).

<!-- needs:begin (generated by scripts/needs.py render; do not edit) -->
| Need | Contexts | Level | Why |
| --- | --- | --- | --- |
| `git` (tool) | develop | required | version control and worktrees |
| `cargo` (tool) | develop, test, ci | required | builds and tests the Rust workspace in crates/ |
| `uv` (tool) | develop, ci | required | runs the needs app and prek |
| `just` (tool) | develop | optional | the task runner for every recipe |
| `prek` (tool) | develop | optional | runs the gate hooks |
| `wasm-opt` (tool) | develop | optional | shrinks the layout engine in just wasm-build (binaryen) |
| `cargo-deny` (tool) | develop, ci | optional | licence, advisory and source checks of the dependencies |
| `gh` (tool) | develop | optional | issues and pull requests |
| `claude` (tool) | develop | optional | Claude Code is the agent that works in this repo |
<!-- needs:end -->

## License

Code, schemas and examples: either of the Apache License 2.0 (`LICENSE-APACHE`) or the MIT license (`LICENSE-MIT`), at
your option. Documentation and spec text: CC BY 4.0. The name and logo are not licensed; see `TRADEMARKS.md`.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as
defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
