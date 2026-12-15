#!/usr/bin/env bash
# Prepare a release of the version in Cargo.toml: check that master is pushed and green, turn
# CHANGELOG.md's "Unreleased" section into "## [X.Y.Z] - date", commit that and tag vX.Y.Z.
# Nothing is pushed: the last line prints the push command. Pushing the tag publishes the
# pre-release (release.yml), and after it CI moves master to the next version.
#
#   just tag                # or scripts/release.sh
set -euo pipefail

cd "$(dirname "$0")/.."

fail() {
    echo "error: $*" >&2
    exit 1
}

version=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
tag="v${version}"

[ -n "$version" ] || fail "no version under [workspace.package] in Cargo.toml"
[ "$(git branch --show-current)" = "master" ] || fail "releases are cut from master"

# Other files may hold your own work in progress; these two must be committed.
if ! git diff --quiet HEAD -- Cargo.toml CHANGELOG.md; then
    fail "Cargo.toml or CHANGELOG.md has uncommitted changes"
fi

git fetch --quiet --tags origin master
[ "$(git rev-parse HEAD)" = "$(git rev-parse origin/master)" ] ||
    fail "master is not the same as origin/master: push (or pull) first"

if git rev-parse -q --verify "refs/tags/${tag}" >/dev/null; then
    fail "${tag} already exists"
fi

grep -q '^## \[Unreleased\]$' CHANGELOG.md || fail "CHANGELOG.md has no '## [Unreleased]' section"

entries=$(awk '/^## \[Unreleased\]$/ { on = 1; next } on && /^## \[/ { exit } on' CHANGELOG.md)
grep -q '[^[:space:]]' <<< "$entries" || fail "the Unreleased section of CHANGELOG.md is empty"

if command -v gh >/dev/null; then
    ci=$(gh run list --commit "$(git rev-parse HEAD)" --workflow CI --json status,conclusion \
        -q '.[0] | "\(.status) \(.conclusion)"' 2>/dev/null || true)

    case "$ci" in
        "completed success") ;;
        "") fail "no CI run for this commit yet" ;;
        *) fail "CI for this commit is '${ci}': wait for it to pass" ;;
    esac
else
    echo "warning: gh is not installed, so CI was not checked" >&2
fi

sed -i "s/^## \[Unreleased\]$/## [${version}] - $(date +%Y-%m-%d)/" CHANGELOG.md
git commit --quiet -s -m "chore(release): ${tag}" -- CHANGELOG.md
git tag -a "$tag" -m "Aujar ${version}"

echo "Ready: ${tag} is tagged on $(git rev-parse --short HEAD)."
echo "Publish the pre-release with:"
echo "  git push origin master ${tag}"
