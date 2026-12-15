#!/usr/bin/env bash
# Cut a release: work out the next version from the one in Cargo.toml (patch, minor or major),
# write it everywhere (scripts/set-version.sh), turn CHANGELOG.md's "Unreleased" section into
# "## [X.Y.Z] - date" under a fresh empty "Unreleased", commit that and tag vX.Y.Z.
#
# The Release workflow runs this (Actions > Release > Run workflow, or `just publish minor`),
# then pushes the commit and the tag and builds the pre-release from them. Nothing is pushed
# here. On CI it writes `version` and `tag` to $GITHUB_OUTPUT.
#
#   scripts/release.sh patch|minor|major
set -euo pipefail

cd "$(dirname "$0")/.."

fail() {
    echo "error: $*" >&2
    exit 1
}

bump="${1:-patch}"

current=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
[[ "$current" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]] || fail "unexpected version '${current}' in Cargo.toml"

major=${BASH_REMATCH[1]}
minor=${BASH_REMATCH[2]}
patch=${BASH_REMATCH[3]}

case "$bump" in
    patch) next="${major}.${minor}.$((patch + 1))" ;;
    minor) next="${major}.$((minor + 1)).0" ;;
    major) next="$((major + 1)).0.0" ;;
    *) fail "usage: $0 patch|minor|major (got '${bump}')" ;;
esac

tag="v${next}"

[ "$(git branch --show-current)" = "master" ] || fail "releases are cut from master"

# What the release commit contains. These must have no uncommitted changes, so nothing else
# slips into it (other files may hold work in progress).
mapfile -t files < <(git ls-files '*Cargo.toml' Cargo.lock CHANGELOG.md packaging/arch/PKGBUILD \
    docs/FEATURE_MATRIX.md ':!:third_party/**' ':!:integrations/**')

git diff --quiet HEAD -- "${files[@]}" || fail "uncommitted changes in: $(git diff --name-only HEAD -- "${files[@]}" | tr '\n' ' ')"

if git rev-parse -q --verify "refs/tags/${tag}" >/dev/null ||
    git ls-remote --exit-code --tags origin "refs/tags/${tag}" >/dev/null 2>&1; then
    fail "${tag} already exists"
fi

grep -q '^## \[Unreleased\]$' CHANGELOG.md || fail "CHANGELOG.md has no '## [Unreleased]' section"

entries=$(awk '/^## \[Unreleased\]$/ { on = 1; next } on && /^## \[/ { exit } on' CHANGELOG.md)
grep -q '[^[:space:]]' <<< "$entries" ||
    fail "the Unreleased section of CHANGELOG.md is empty: say what changed before releasing"

scripts/set-version.sh "$next"

# The released entries get their version and date; a fresh "Unreleased" collects what comes next.
sed -i "s/^## \[Unreleased\]$/## [Unreleased]\n\n## [${next}] - $(date -u +%Y-%m-%d)/" CHANGELOG.md

git commit --quiet -s -m "chore(release): ${tag}" -- "${files[@]}"
git tag -a "$tag" -m "Aujar ${next}"

echo "${current} -> ${next}: committed and tagged ${tag} on $(git rev-parse --short HEAD)"

if [ -n "${GITHUB_OUTPUT:-}" ]; then
    {
        echo "version=${next}"
        echo "tag=${tag}"
    } >> "$GITHUB_OUTPUT"
fi
