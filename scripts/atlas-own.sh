#!/usr/bin/env bash
# atlas-own.sh - run `evocaslab-atlas` built from this checkout, never the one installed on PATH.
#
# Usage: scripts/atlas-own.sh <atlas arguments>
#
# The `dev-flow` hook names it in TIERLINE_ATLAS_BIN: an installed atlas older than this repo's own model
# fails `atlas check` on a model that is right.
set -euo pipefail

exec cargo run --quiet --locked --manifest-path "$(dirname "$0")/../Cargo.toml" -p evocaslab-atlas -- "$@"
