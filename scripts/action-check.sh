#!/usr/bin/env bash
# The body of action.yml: fetch one release archive of evocaslab-atlas, verify it, run `check`.
# Usage (environment only): ACTION_PATH, ATLAS_VERSION (may be empty), ATLAS_WORKSPACE, ATLAS_STRICT, GH_TOKEN,
# plus the runner's RUNNER_OS, RUNNER_ARCH and RUNNER_TEMP.
set -euo pipefail

repo=evocaslab/atlas

version="$ATLAS_VERSION"
if [[ -z "$version" ]]; then
    # The version of the tree the caller pinned (a tag or a commit SHA), never "latest".
    version="v$(sed -n 's/^version = "\(.*\)"$/\1/p' "$ACTION_PATH/Cargo.toml" | head -n 1)"
fi

ext=tar.gz
case "$RUNNER_OS-$RUNNER_ARCH" in
    Linux-X64) target=x86_64-unknown-linux-musl ;;
    Linux-ARM64) target=aarch64-unknown-linux-musl ;;
    macOS-X64) target=x86_64-apple-darwin ;;
    macOS-ARM64) target=aarch64-apple-darwin ;;
    Windows-X64)
        target=x86_64-pc-windows-msvc
        ext=zip
        ;;
    *)
        echo "::error::no evocaslab-atlas release binary for $RUNNER_OS $RUNNER_ARCH"
        exit 1
        ;;
esac

name="evocaslab-atlas-$target-$version"
dir="$(mktemp -d "$RUNNER_TEMP/atlas.XXXXXX")"
gh release download "$version" --repo "$repo" --pattern "$name.$ext" --dir "$dir"
# Fails unless the archive was built by the release workflow for this repo.
gh attestation verify "$dir/$name.$ext" --repo "$repo" \
    --signer-workflow evocaslab/.github/.github/workflows/rust-cli-release.yml

if [[ "$ext" == zip ]]; then
    # Git Bash has no unzip; Windows' own tar reads zip files.
    (cd "$dir" && "$SYSTEMROOT/System32/tar.exe" -xf "$name.$ext")
else
    tar -xzf "$dir/$name.$ext" -C "$dir"
fi

args=(check)
if [[ "$ATLAS_STRICT" == true ]]; then
    args+=(--strict)
fi
args+=("$ATLAS_WORKSPACE")
# On Windows, Git Bash finds the .exe without the suffix.
"$dir/$name/evocaslab-atlas" "${args[@]}"
