<picture>
  <source media="(prefers-color-scheme: dark)" srcset="branding/generated/banner-dark.svg">
  <img alt="atlas" src="branding/generated/banner.svg" width="96">
</picture>

# atlas

<!-- dossier:readme-badges:start -->

[![CI](https://github.com/evocaslab/atlas/actions/workflows/check.yml/badge.svg)](https://github.com/evocaslab/atlas/actions/workflows/check.yml) [![Release](https://img.shields.io/github/v/tag/evocaslab/atlas?sort=semver&label=release)](https://github.com/evocaslab/atlas/tags) [![License](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](https://github.com/evocaslab/atlas/blob/HEAD/LICENSE) ![MSRV 1.100](https://img.shields.io/badge/MSRV-1.100-blue) [![Docs](https://img.shields.io/badge/docs-site-blue)](https://docs.evocaslab.com/atlas/)

<!-- dossier:readme-badges:end -->

For teams whose architecture diagrams drift from the code. atlas keeps a repo's architecture as YAML files next to the
code, fails a check when the files name something the code no longer has, and draws the diagrams from them. A coding
agent can read the same files before it changes the code.

Status: experimental. The latest release is [v0.2.0](https://github.com/evocaslab/atlas/releases/tag/v0.2.0); the
format is `atlas/0` and may still change. Nothing is on crates.io, PyPI or npm yet.

Docs: <https://docs.evocaslab.com/atlas/>, with a first run, tasks and the CLI reference.

## Install

Take the archive for your system from the [release page](https://github.com/evocaslab/atlas/releases/tag/v0.2.0):
Linux (gnu or musl) and macOS on x86-64 and arm64, Windows on x86-64. On Linux x86-64:

```bash
base=https://github.com/evocaslab/atlas/releases/download/v0.2.0
name=evocaslab-atlas-x86_64-unknown-linux-gnu-v0.2.0
curl -fLO "$base/$name.tar.gz"
curl -fLO "$base/SHA256SUMS"
sha256sum --ignore-missing -c SHA256SUMS
tar -xzf "$name.tar.gz"
install -Dm755 "$name/evocaslab-atlas" ~/.local/bin/evocaslab-atlas
evocaslab-atlas --version
```

Or build the latest release with Rust:

<!-- dossier:readme-install:start -->

```bash
cargo install --locked --git https://github.com/evocaslab/atlas --tag v0.2.0 evocaslab-atlas
```

<!-- dossier:readme-install:end -->

Or build the newest code:
`cargo install --locked --git https://github.com/evocaslab/atlas evocaslab-atlas`. The command is `evocaslab-atlas`,
not `atlas`, which is Ariga's database tool.

## Quick start

Run this in the root of your repo. `init` drafts a model in `docs/atlas` from Cargo workspace members, Compose services
and `CREATE TABLE` statements; a repo with none of these needs a model written by hand ([format](docs/format.md)).

```bash
evocaslab-atlas init                             # writes docs/atlas
evocaslab-atlas check                            # exit 1: model and code disagree; 2: could not check
evocaslab-atlas render overview --format svg -o overview.svg  # draws the view docs/atlas/views/overview.yaml
```

For a Compose file with the services `api` and `db`, `check` prints:

```text
atlas check ok: workspace shop: 3 elements, 1 relations, 1 views; 3 tags resolved, 0 not checkable; ...
```

Take the Compose file away and it fails, one line per element:

```text
error: elements/shop.api.yaml: compose-service `api`: no compose file found under ...
```

`render <view> docs/atlas -o view.html` writes one HTML file instead of an SVG. A long chain folds with `--wrap 16:9` for
a slide or `--wrap 9:16` for a phone.

## Read more

+ [Format](docs/format.md): the `atlas/0` model and the CLI (`validate`, `check-tags`, `check`, `init`, `query`, `summary`, `diff`, `render`, `export mermaid|plantuml|likec4|diagram`, `agent-help`).
+ [Words: model vs renderer](docs/boundaries.md): what each shared word means in each context.
+ [Why atlas](WHY.md): other tools and when to pick one instead.
+ [Architecture](docs/architecture.md) and [user stories](docs/user-stories.md): the parts and who uses them.
+ [Branding](branding/README.md): node-map mark, animated mark, colours, type; [brand book](docs/brand.md) and [brand.yaml](branding/brand.yaml).
+ [Contributing](CONTRIBUTING.md) and [security policy](SECURITY.md). CI runs the gate on every pull request:
  [![check](https://github.com/evocaslab/atlas/actions/workflows/check.yml/badge.svg?branch=main)](https://github.com/evocaslab/atlas/actions/workflows/check.yml).
  A second, report-only workflow ([speed.yml](.github/workflows/speed.yml)) compares the layout's instruction counts
  with the base; it blocks nothing.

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

## Check a model in a commit hook

The repo offers the `atlas-check` hook to [prek](https://github.com/j178/prek) and pre-commit. It runs the
`evocaslab-atlas` already on your `PATH` (install it with
`cargo install --locked --git https://github.com/evocaslab/atlas evocaslab-atlas`) and builds nothing.

```yaml
repos:
  - repo: https://github.com/evocaslab/atlas
    rev: <commit SHA that has .pre-commit-hooks.yaml>
    hooks:
      - id: atlas-check
        args: [docs/atlas] # the default; add --strict to fail on warnings
```

## Use with AI agents

The repo ships one agent skill, [skills/atlas/SKILL.md](skills/atlas/SKILL.md): how an agent reads the model before a
change and updates it with the change. It runs no scripts and fetches nothing. Copy the `skills/atlas` folder into your
agent's skills directory (for Claude Code, `.claude/skills/`) to use it. This repo's own rules for agents are in
[AGENTS.md](AGENTS.md).

`evocaslab-atlas agent-help` prints the commands, flags, exit codes and the JSON contract as plain text. Every `--json`
output (`query`, `diff`, `validate`, `check-tags`, `check`) is one object with a `schema_version` key (now `1`; a removed
or renamed key raises it). The three checks list their findings in it as `diagnostics`
([format](docs/format.md#findings-as-json)).

## Work on this repo

| Goal | Command | Needs |
| --- | --- | --- |
| Validate the sample model | `just atlas-validate` (or `cargo run -p evocaslab-atlas -- validate crates/atlas/tests/samples/library`) | `cargo` |
| Draw the [dev-flow timeline](docs/architecture/dev-flow/timeline.svg) | `evocaslab-atlas render timeline docs/architecture/dev-flow --format svg -o docs/architecture/dev-flow/timeline.svg` | the CLI |
| Build the [docs site](https://docs.evocaslab.com/atlas/) into `_site/` (`just docs-site-check` fails on a script, inline style or broken link) | `just docs-site` | `uv` |
| Check this repo (the gate: prek hooks on all files) | `just q-check` | `just`, `prek`, `uv`, `cargo` |
| Check a rendered page's accessibility without a browser (language, headings, ids, names of controls) | `scripts/page_a11y.py view.html` | `uv` |
| Tag a release (`push` publishes it) | `just release <version> [push]` | `just`, `git`, the gate's tools |
| Rebuild the page's layout engine after a change in `crates/diagram-wasm` | `just wasm-build` | `wasm-opt` (binaryen) |
| The same on a machine that may not compile this repo: a GitHub runner builds your uncommitted sources | `git add` them, `just wasm-hosted`, then commit them with the two files | `gh` |
| Count the layout's instructions ([crates/speed](crates/speed/README.md)) | `cargo bench -p evocaslab-atlas-speed --bench layout` | `valgrind`, `gungraun-runner` |

The `diagrams` hook redraws the timeline SVG when its model changes; after a renderer change, `cargo test` fails until
you run the timeline command above. Stage the new SVG with the change. Its example times are illustrative.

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
| `valgrind` (tool) | develop, ci | optional | counts instructions for the benchmarks in crates/speed |
| `valgrind,libc6-dbg` (package) | develop, ci [linux] | optional | valgrind reads the C library's debug symbols in the benchmarks in crates/speed |
| `gungraun-runner` (tool) | develop, ci | optional | runs the benchmarks in crates/speed; same version as gungraun |
| `gh` (tool) | develop | optional | issues and pull requests |
| `claude` (tool) | develop | optional | Claude Code is the agent that works in this repo |
<!-- needs:end -->

## How this is built

Most of this code and documentation is written by AI coding agents (Claude Code and others) under the maintainer's
direction. Changes pass the repository's automated checks before they land: tests, lints and secret scans. Dependency
checks run nightly. Not every line is reviewed by a person. The working rules are in [AGENTS.md](AGENTS.md).

## License

Code, schemas and examples: either of the Apache License 2.0 (`LICENSE-APACHE`) or the MIT license (`LICENSE-MIT`), at
your option. Documentation and spec text: CC BY 4.0. The name and logo are not licensed; see `TRADEMARKS.md`.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in the work by you, as
defined in the Apache-2.0 license, shall be dual licensed as above, without any additional terms or conditions.
