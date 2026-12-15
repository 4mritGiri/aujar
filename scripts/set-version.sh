#!/usr/bin/env bash
# Set Aujar's version everywhere it is written: the workspace version (every crate and app uses
# it), the `aujar-* = { path = ..., version = ... }` dependency lines, Cargo.lock, the Arch
# PKGBUILD and the feature matrix. CI runs it after each release (`release.yml`, job `bump`);
# run it by hand to start a larger version:  scripts/set-version.sh 0.3.0
set -euo pipefail

cd "$(dirname "$0")/.."

new="${1:-}"

if ! [[ "$new" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
    echo "usage: $0 X.Y.Z (got '${new}')" >&2
    exit 2
fi

old=$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)

if [ -z "$old" ]; then
    echo "no version under [workspace.package] in Cargo.toml" >&2
    exit 1
fi

if [ "$old" = "$new" ]; then
    echo "already at $new"
    exit 0
fi

esc_old=${old//./\\.}

# The workspace version, under [workspace.package] only.
sed -i "/^\[workspace\.package\]/,/^\[/s/^version = \"${esc_old}\"$/version = \"${new}\"/" Cargo.toml

# Dependency lines on Aujar's own crates, in every manifest (not third_party or the NexDesk
# submodule, which have their own versions).
git ls-files '*Cargo.toml' ':!:third_party/**' ':!:integrations/**' | while read -r manifest; do
    sed -i -E "s/^(aujar-[a-z0-9-]+ = \{ path = \"[^\"]+\", version = \")${esc_old}\"/\1${new}\"/" "$manifest"
done

# Arch: a new upstream version starts again at pkgrel 1.
sed -i -E "s/^pkgver=${esc_old}$/pkgver=${new}/; s/^pkgrel=[0-9]+$/pkgrel=1/" packaging/arch/PKGBUILD

sed -i "s/\*\*v${esc_old}\*\*/**v${new}**/" docs/FEATURE_MATRIX.md

# Only Aujar's own entries change in the lock file.
cargo update --workspace --offline --quiet 2>/dev/null || cargo update --workspace --quiet

left=$(git grep -n -E "(aujar-[a-z0-9-]+ = \{ path = [^}]*version = \"|^version = \"|^pkgver=)${esc_old}\b" \
    -- '*Cargo.toml' packaging/arch/PKGBUILD ':!:third_party/**' ':!:integrations/**' || true)

if [ -n "$left" ]; then
    echo "still at ${old}:" >&2
    echo "$left" >&2
    exit 1
fi

echo "version ${old} -> ${new}"
