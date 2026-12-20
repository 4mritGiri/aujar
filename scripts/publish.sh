#!/usr/bin/env bash
# Start, preview and tidy up releases. The Release workflow does the real work (bump, changelog,
# tag, build, publish: see .github/workflows/release.yml); this checks beforehand what would make
# it fail, so a release is not started only to stop at its first step.
#
#   scripts/publish.sh dry   [patch|minor|major]   what a release would be, and whether it can run
#   scripts/publish.sh run   [patch|minor|major]   the same checks, then start the release
#   scripts/publish.sh tag   vX.Y.Z                build and publish a tag that already exists
#   scripts/publish.sh clean vX.Y.Z                delete a tag that has no release, here and on GitHub
#   scripts/publish.sh status                      the latest release runs
#
# Releases are cut from origin/master as GitHub has it, so the checks look there, not at the
# working tree: local changes do not go into a release either way.
set -euo pipefail

cd "$(dirname "$0")/.."

repo="4mritGiri/aujar"
actions="https://github.com/${repo}/actions/workflows/release.yml"

fail() {
    echo "error: $*" >&2
    exit 1
}

ok() { echo "  ✓ $*"; }
bad() {
    echo "  ✗ $*"
    problems=$((problems + 1))
}

need_gh() {
    command -v gh >/dev/null || fail "the GitHub CLI (gh) is needed: https://cli.github.com"
    gh auth status >/dev/null 2>&1 || fail "gh is not logged in: run 'gh auth login'"
}

valid_tag() {
    [[ "$1" =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "'$1' is not a vX.Y.Z tag"
}

# Version under [workspace.package] in a Cargo.toml given on stdin.
workspace_version() {
    sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p'
}

next_version() {
    local current=$1 bump=$2
    [[ "$current" =~ ^([0-9]+)\.([0-9]+)\.([0-9]+)$ ]] || fail "unexpected version '${current}'"
    local major=${BASH_REMATCH[1]} minor=${BASH_REMATCH[2]} patch=${BASH_REMATCH[3]}

    case "$bump" in
        patch) echo "${major}.${minor}.$((patch + 1))" ;;
        minor) echo "${major}.$((minor + 1)).0" ;;
        major) echo "$((major + 1)).0.0" ;;
        *) fail "the step is patch, minor or major (got '${bump}')" ;;
    esac
}

# Everything the workflow's first job would stop at, checked against origin/master.
preflight() {
    local bump=$1
    problems=0

    need_gh
    git fetch --quiet --tags origin master

    local head current next tag ci entries
    head=$(git rev-parse origin/master)
    current=$(git show origin/master:Cargo.toml | workspace_version)
    next=$(next_version "$current" "$bump")
    tag="v${next}"

    echo "Release: ${current} -> ${next} (${bump}), from origin/master at ${head:0:9}"
    echo ""

    if [ "$(git rev-parse HEAD)" = "$head" ]; then
        ok "your checkout is origin/master"
    else
        echo "  • your checkout ($(git branch --show-current || true) at $(git rev-parse --short HEAD)) is not" \
            "origin/master: only what is pushed to master is released"
    fi

    ci=$(gh run list --repo "$repo" --commit "$head" --workflow CI --json status,conclusion \
        -q '.[0] | "\(.status) \(.conclusion)"')
    case "$ci" in
        "completed success") ok "CI passed on ${head:0:9}" ;;
        "") bad "CI has not run on ${head:0:9}" ;;
        completed*) bad "CI failed on ${head:0:9} (${ci#completed })" ;;
        *) bad "CI on ${head:0:9} is still ${ci%% *}: wait for it (gh run watch)" ;;
    esac

    if git rev-parse -q --verify "refs/tags/${tag}" >/dev/null ||
        git ls-remote --exit-code --tags origin "refs/tags/${tag}" >/dev/null 2>&1; then
        bad "${tag} already exists (just publish-tag ${tag} builds it; just publish-clean ${tag} removes it)"
    else
        ok "${tag} does not exist yet"
    fi

    entries=$(git show origin/master:CHANGELOG.md |
        awk '/^## \[Unreleased\]$/ { on = 1; next } on && /^## \[/ { exit } on')
    if grep -q '[^[:space:]]' <<< "$entries"; then
        ok "CHANGELOG.md says what changed ($(grep -c '^[-*] ' <<< "$entries" || true) entries)"
    else
        bad "the Unreleased section of CHANGELOG.md is empty on master: say what changed first"
    fi

    echo ""
    echo "Publishes the $([[ "$next" == 0.* ]] && echo "pre-release" || echo "release") 'Aujar ${next}' with:"
    echo "  🐧 Aujar for Linux (x86_64, aarch64): .deb, .rpm, .tar.gz"
    echo "  🖱  Mouse Borders for Linux, macOS and Windows"
    echo "  🖥  NexDesk for Linux (x86_64, aarch64)"
    echo "  🔒 SHA256SUMS, and release notes from the changelog"
    echo ""
}

cmd="${1:-}"
shift || true

case "$cmd" in
    dry)
        preflight "${1:-patch}"
        if [ "$problems" -eq 0 ]; then
            echo "Ready: just publish ${1:-patch}"
        else
            echo "Not ready: ${problems} thing(s) to fix above."
            exit 1
        fi
        ;;
    run)
        bump="${1:-patch}"
        preflight "$bump"
        [ "$problems" -eq 0 ] || fail "not starting the release: ${problems} thing(s) to fix above"
        gh workflow run release.yml --repo "$repo" --ref master -f bump="$bump"
        echo "✅ Release started. Follow it: gh run watch   (or ${actions})"
        ;;
    tag)
        tag="${1:-}"
        valid_tag "$tag"
        need_gh
        git ls-remote --exit-code --tags origin "refs/tags/${tag}" >/dev/null 2>&1 ||
            fail "${tag} is not on GitHub"
        gh workflow run release.yml --repo "$repo" --ref master -f tag="$tag"
        echo "✅ Publishing ${tag}. Follow it: gh run watch   (or ${actions})"
        ;;
    clean)
        tag="${1:-}"
        valid_tag "$tag"
        need_gh
        # A published release points at its tag: delete it deliberately first, not by accident here.
        if gh release view "$tag" --repo "$repo" >/dev/null 2>&1; then
            fail "${tag} has a GitHub release; delete that first if you mean to: gh release delete ${tag} --repo ${repo}"
        fi
        echo "This deletes the tag ${tag} here and on GitHub. The release commit stays on master."
        read -r -p "Type ${tag} to go on: " answer
        [ "$answer" = "$tag" ] || fail "nothing deleted"
        git tag -d "$tag" 2>/dev/null || echo "  (no local tag ${tag})"
        git push origin ":refs/tags/${tag}" 2>/dev/null || echo "  (no tag ${tag} on GitHub)"
        echo "✅ ${tag} removed."
        ;;
    status)
        need_gh
        gh run list --repo "$repo" --workflow release.yml --limit 5
        ;;
    *)
        sed -n '6,10p' "$0" | sed 's/^# //'
        exit 2
        ;;
esac
