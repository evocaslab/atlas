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

# Bulwark static scan (Semgrep, osv, gitleaks); needs `bulwark` on PATH and BULWARK_RULES set to its rules directory
[group('quality')]
q-bulwark:
    BULWARK_SEMGREP="${BULWARK_SEMGREP:-uvx --from semgrep semgrep}" bulwark scan static . --rules "${BULWARK_RULES:?set BULWARK_RULES to the bulwark rules directory}" --fail-on medium

# Rebuild the committed layout engine crates/diagram/assets/diagram.wasm (needs wasm-opt)
[group('wasm')]
wasm-build:
    scripts/wasm.sh build

# Fail when the committed wasm module is older than its Rust sources (no build, no toolchain)
[group('wasm')]
wasm-check:
    scripts/wasm.sh check

# Validate an atlas workspace (default: the library sample)
[group('atlas')]
atlas-validate dir="crates/atlas/tests/samples/library":
    cargo run --quiet --locked -p evocaslab-atlas -- validate "$1"
