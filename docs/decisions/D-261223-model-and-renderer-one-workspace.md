---
id: D-261223-model-and-renderer-one-workspace
status: accepted
date: 2026-12-23
reopen_when: the renderer needs its own release cycle or a consumer outside this workspace, or another reason from the HQ service-boundaries page holds
---

# The model and the renderer stay one workspace, in separate crates

## Context

The tool has two contexts that give some words different meanings: the architecture model (`crates/atlas`) and the
diagram renderer (`crates/diagram`, with `crates/diagram-wasm`). The words are listed in
[boundaries.md](../boundaries.md). This records the choice already in force there and in `AGENTS.md`.

## Drivers

- One change to the exporter and the renderer lands as one commit with its golden files.
- The renderer does not learn model words.

## Considered options

| Option | Fits the drivers | Cost | Hard to undo | Evidence |
| --- | --- | --- | --- | --- |
| **One workspace, separate crates, the model depends on the renderer and never the reverse** (chosen) | yes | a layering check | no: a crate can move out later | `crates/atlas/Cargo.toml`, `scripts/boundaries.sh` |
| Two repositories | partly: a change across both needs two releases | versioning and pinning between them | yes | none |
| One crate | no: nothing keeps the words apart | none now | no | none |

## Decision

In the context of one tool with two meanings for several words, facing changes that often touch both sides, we chose one
workspace with a one-way dependency over two repositories or one crate, to achieve single-commit changes with a clear
layer, accepting that the renderer is not versioned on its own for that purpose.

## Consequences

- Good: the diagram model YAML is the one shared shape, and its owner is the renderer's schema.
- Bad: the rule needs a check; `scripts/boundaries.sh` runs it in the dossier hook.
