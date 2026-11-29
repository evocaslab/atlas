# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- The crates live in this repo: `evocaslab-atlas` (model, CLI), `evocaslab-atlas-diagram` (renderer, CLI behind the
  `cli` feature) and `evocaslab-atlas-diagram-wasm` (the page's layout engine).
- `evocaslab-atlas agent-help`: the commands, flags, exit codes and the JSON contract as plain text.
- `schema_version` (now `1`) in every `--json` output.
- CI, the gate (`just q-check`), synthetic sample models and golden files.

### Security

- `query drift` reads only paths inside the repo root: a model path that is absolute or holds `..` is skipped.

## [0.1.0]

- Version set in `Cargo.toml`; not released or published.
