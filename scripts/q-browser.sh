#!/usr/bin/env bash
# Usage: q-browser.sh [browser]   (default: chromium)
# Runs the browser test of page mode with a headless Chromium-based browser.
set -euo pipefail

browser="$(command -v "${1:-chromium}")" || {
    echo "q-browser: no browser '${1:-chromium}' on PATH" >&2
    exit 1
}

# A snap browser reads no hidden folder, so its page goes under the snap's own folder.
if [[ "${browser}" == /snap/* ]]; then
    export ATLAS_BROWSER_DIR="${HOME}/snap/chromium/common/atlas-test"
fi

ATLAS_BROWSER="${browser}" cargo test --locked -p evocaslab-atlas --test embed -- --ignored
