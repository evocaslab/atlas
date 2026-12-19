#!/usr/bin/env bash
# Cut a release: a local annotated tag vX.Y.Z on main. Nothing is pushed: a pushed tag runs release.yml, which
# creates the GitHub release, so the maintainer pushes it by hand.
# Usage: scripts/release.sh <version>
#   <version>  e.g. 1.2.0, no "v"; must equal the workspace version in Cargo.toml
# Steps: clean tree on main, main equals origin/main, tag free, version matches, a CHANGELOG.md section
# "## [<version>]", the full gate, then `git tag -a`. Tags are never moved or deleted.
set -euo pipefail

usage() {
    sed -n '2,7s/^# \{0,1\}//p' "${0}" >&2
    exit 2
}

fail() {
    echo "release: ${1}" >&2
    exit 1
}

[[ $# -eq 1 && "${1}" != -h && "${1}" != --help ]] || usage

version="${1}"
[[ "${version}" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "'${version}' is not a version like 1.2.0"
tag="v${version}"

cd "$(git rev-parse --show-toplevel)"
manifest="$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)"
[[ "${version}" == "${manifest}" ]] || fail "${version} differs from Cargo.toml version ${manifest}"
status="$(git status --porcelain)"
[[ -z "${status}" ]] || fail "the working tree is not clean"
branch="$(git rev-parse --abbrev-ref HEAD)"
[[ "${branch}" == main ]] || fail "on ${branch}, release from main"
git fetch --quiet origin main
head="$(git rev-parse HEAD)"
landed="$(git rev-parse FETCH_HEAD)"
[[ "${head}" == "${landed}" ]] || fail "main differs from origin/main"
if git rev-parse -q --verify "refs/tags/${tag}" >/dev/null; then
    fail "tag ${tag} already exists"
fi
grep -qF "## [${version}]" CHANGELOG.md || fail "CHANGELOG.md has no '## [${version}]' section"

just q-check

git tag -a "${tag}" -m "Release ${tag}"
echo "release: created tag ${tag} on ${head}"
echo "release: not pushed (git push origin ${tag} publishes the GitHub release)"
