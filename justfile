# Recipes: `just` lists them. The crates live in `crates/` (atlas, diagram, diagram-wasm).

set positional-arguments
set quiet

# List all recipes
[private]
@default:
    just --list --unsorted --justfile {{ justfile() }}

# The gate: every prek hook on all files; fixers rewrite files, run again until it passes
[group('quality')]
q-check:
    prek run --all-files
    prek run --all-files --hook-stage pre-push

# Tag vX.Y.Z from a gate-green, landed main; `push` also pushes the tag, which publishes the release
[group('release')]
release version push="":
    scripts/release.sh "{{ version }}" "{{ push }}"

# Format check of every crate (`cargo fmt --all` rewrites)
[group('quality')]
q-fmt:
    cargo fmt --all --check

# Clippy on every crate and target, warnings are errors
[group('quality')]
q-clippy:
    cargo clippy --workspace --all-targets --locked -- -D warnings

# Every test; `UPDATE_GOLDEN=1 just q-test` rewrites the golden files (read their diff before committing)
[group('quality')]
q-test *args:
    cargo test --workspace --locked "$@"

# API docs of every crate, warnings are errors
[group('quality')]
q-doc:
    RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --locked

# Licenses, advisories and sources of the dependencies (needs cargo-deny)
[group('quality')]
q-deny:
    cargo deny check

# The browser test of page mode (not in the gate): one script runs several SVGs of a page apart
[group('quality')]
q-browser browser='chromium':
    ./scripts/q-browser.sh "$@"

# Ommascan static scan (Semgrep, osv, gitleaks); needs `ommascan` on PATH and OMMASCAN_RULES (its rules)
[group('quality')]
q-ommascan:
    OMMASCAN_SEMGREP="${OMMASCAN_SEMGREP:-uvx --from semgrep semgrep}" ommascan scan static . --rules "${OMMASCAN_RULES:?set OMMASCAN_RULES to the ommascan rules directory}" --fail-on medium

# Rebuild the committed layout engine crates/diagram/assets/diagram.wasm (needs wasm-opt)
[group('wasm')]
wasm-build:
    scripts/wasm.sh build

# Build the pushed branch's layout engine on a GitHub runner and copy it back (needs gh)
[group('wasm')]
wasm-hosted:
    scripts/wasm.sh hosted

# Fail when the committed wasm module is older than its Rust sources (no build, no toolchain)
[group('wasm')]
wasm-check:
    scripts/wasm.sh check

# Build the docs site into _site/ (docs/site and docs/*.md; open _site/index.html)
[group('docs')]
docs-site:
    scripts/docs_site.py build

# Build the docs site in a temp folder and fail on a script, inline style, event handler or broken link
[group('docs')]
docs-site-check:
    scripts/docs_site.py check

# Validate an atlas workspace (default: the library sample)
[group('atlas')]
atlas-validate dir="crates/atlas/tests/samples/library":
    cargo run --quiet --locked -p evocaslab-atlas -- validate "$1"
