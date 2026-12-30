#!/usr/bin/env bash
# Cut a release: an annotated tag vX.Y.Z on main. A pushed tag runs release.yml, which creates the GitHub release,
# so the tag is pushed only on the maintainer's word: `push`, or by hand.
# Usage: scripts/release.sh <version> [push]
#   <version>  e.g. 1.2.0, no "v"; must equal the workspace version in Cargo.toml
#   push       also push the tag to origin (`just repos-release` in HQ calls it so)
# Steps: clean tree on main, main equals origin/main, tag free, version matches, a CHANGELOG.md section
# "## [<version>]", the full gate, then `git tag -a`. Tags are never moved or deleted.
set -euo pipefail

usage() {
    sed -n '2,8s/^# \{0,1\}//p' "${0}" >&2
    exit 2
}

fail() {
    echo "release: ${1}" >&2
    exit 1
}

[[ $# -ge 1 && $# -le 2 && "${1}" != -h && "${1}" != --help ]] || usage

version="${1}"
push="${2:-}"
[[ -z "${push}" || "${push}" == push ]] || usage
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
if [[ "${push}" == push ]]; then
    git push origin "${tag}"
    echo "release: pushed ${tag}"
else
    echo "release: not pushed (git push origin ${tag} publishes the GitHub release)"
fi
