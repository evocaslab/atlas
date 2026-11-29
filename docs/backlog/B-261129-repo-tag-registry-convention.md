---
id: B-261129-repo-tag-registry-convention
status: todo
requested: 2026-11-29
area: code
size: s
priority: -3
request: R-2611290034-f95d
---

# `repo` tag check reads one host repo's registry layout

`crates/atlas/src/tags.rs` (`repo_known`) accepts a `repo:` source tag when `repos/<ref>` exists or a file under
`registry/shared/` names it: the folder layout of the repo the tool came from, not a general rule. Make the
lookup configurable (a list of folders or registry files in `atlas.yaml`) and keep the manifest `sources` path as
the default.

**Done when.** A test passes a workspace whose registry lives elsewhere; `docs/format.md` describes the setting.
