# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- The crates live in this repo: `evocaslab-atlas` (model, CLI), `evocaslab-atlas-diagram` (renderer, CLI behind the
  `cli` feature) and `evocaslab-atlas-diagram-wasm` (the page's layout engine).
- `evocaslab-atlas agent-help`: the commands, flags, exit codes and the JSON contract as plain text.
- `schema_version` (now `1`) in every `--json` output.
- `docs/architecture/dev-flow`: the path from commit to release as an atlas model, and the dev-flow section in AGENTS.md.
- CI, the gate (`just q-check`), synthetic sample models and golden files.
- `repo-registry` in `atlas.yaml`: the folders and files where `check-tags` looks up a `repo` tag (default
  `[repos, registry/shared]`, the earlier fixed layout).

### Changed

- A diagram model without `lang:` is now English: the legend, column headings and captions, and the page's first UI
  language (a viewer's own choice, kept in the browser, still wins). `lang: uk` keeps the Ukrainian page; the edit
  panel now writes `lang: uk` and clears the line for English.
- The page's toolbar, panels and dialogs are written in English in the HTML; the in-browser dictionary now turns
  English into Ukrainian and runs only when the page language is Ukrainian.
- Calmer highlight in interactive flowcharts: the chosen box has a 2 px border and the rest fades to 55 % opacity, so
  its text stays readable.

### Security

- `query drift` reads only paths inside the repo root: a model path that is absolute or holds `..` is skipped.

## [0.1.0]

- Version set in `Cargo.toml`; not released or published.
