#!/usr/bin/env bash
# Layering rule of docs/boundaries.md: the renderer crates never use the model crate. Run by `dossier check` (boundaries).
# Usage: scripts/boundaries.sh   (from the repo root; exit 1 names the files that break the rule, 2 if it cannot tell)
set -euo pipefail

renderer=(crates/diagram crates/diagram-wasm)
for dir in "${renderer[@]}"; do
  [[ -f "${dir}/Cargo.toml" ]] || { echo "boundaries: ${dir}/Cargo.toml not found" >&2; exit 2; }
done

# The model is `evocaslab-atlas` (`evocaslab_atlas` in code); the renderer is `evocaslab-atlas-diagram`, so the name
# must end here. A dependency line, a `[dependencies.…]` table, a `package =` rename and a path in code all match.
status=0
found="$(grep -rlE --include='*.rs' --include=Cargo.toml 'evocaslab[-_]atlas($|[^-_a-z])' "${renderer[@]}")" || status=$?
case "${status}" in
  0) echo "boundaries: these renderer files use the model crate: ${found//$'\n'/ }" >&2; exit 1 ;;
  1) exit 0 ;;
  *) echo "boundaries: grep failed" >&2; exit 2 ;;
esac
