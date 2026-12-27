#!/usr/bin/env bash
# Build the notes for phones (apps/aujar-phone) into a folder that any web server can give out.
# Browsers open folders only for https:// pages and for localhost.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
out="$(realpath -m "${1:-$root/target/phone-page}")"
want="$(grep -A1 '^name = "wasm-bindgen"$' "$root/Cargo.lock" | sed -n 's/^version = "\(.*\)"$/\1/p')"
have="$(wasm-bindgen --version 2>/dev/null | awk '{print $2}' || true)"

if [ "$have" != "$want" ]; then
    echo "wasm-bindgen $want is needed (found: ${have:-none}):" >&2
    echo "  cargo install wasm-bindgen-cli --version $want --locked" >&2
    exit 1
fi

target="${CARGO_TARGET_DIR:-$root/target}"

cargo build --manifest-path "$root/Cargo.toml" --locked -p aujar-phone -p aujar-pdf \
    --target wasm32-unknown-unknown --profile phone
mkdir -p "$out"
cp "$root"/apps/aujar-phone/web/* "$out/"
wasm-bindgen --target web --no-typescript --out-dir "$out" --out-name notes \
    "$target/wasm32-unknown-unknown/phone/aujar_phone.wasm"
# PDFs and scans have a file of their own: it is large, and loaded when it is needed.
wasm-bindgen --target web --no-typescript --out-dir "$out" --out-name pdf \
    "$target/wasm32-unknown-unknown/phone/aujar_pdf.wasm"

# What reads the words of a scan. Its networks need the wide numbers (SIMD) of newer browsers; the notes do not,
# so it is built apart from them.
cargo build --manifest-path "$root/Cargo.toml" --locked -p aujar-ocr --lib \
    --target wasm32-unknown-unknown --profile phone --target-dir "$target/simd" \
    --config 'target.wasm32-unknown-unknown.rustflags = ["-Ctarget-feature=+simd128"]'
wasm-bindgen --target web --no-typescript --out-dir "$out" --out-name ocr \
    "$target/simd/wasm32-unknown-unknown/phone/aujar_ocr.wasm"
cp "$root"/modules/ocr/models/*.onnx "$out/"
cp "$root/modules/ocr/models/README.md" "$out/ocr-models.md"
rm -f "$out/eng.traineddata"

# For Nepali: Tesseract as wasm, and its data. Loaded once, each
# written down here with its checksum.
reader="$root/target/tools/reader"
data=https://github.com/tesseract-ocr/tessdata_fast/raw/87416418657359cb625c412a48b6e1d6d41c29bd
mkdir -p "$reader"

load() {
    if ! echo "$3  $reader/$1" | sha256sum --check --status 2>/dev/null; then
        echo "Loading $1 (only once)" >&2
        curl -fsSL -o "$reader/$1.part" "$2"
        echo "$3  $reader/$1.part" | sha256sum --check --quiet
        mv "$reader/$1.part" "$reader/$1"
    fi
}

load tesseract.tgz https://registry.npmjs.org/tesseract-wasm/-/tesseract-wasm-0.11.0.tgz \
    0d1b399a55028330a3779c331725993ad727db219b9112a899e7bf215ca55014
load nep.traineddata "$data/nep.traineddata" 280ba9450b4f21afbf5985e0de87857b75a972577c50ef0603c141ddde4f1cb8

part() { tar -xzOf "$reader/tesseract.tgz" "package/$1" >"$out/$2"; }

part dist/lib.js tesseract.js
part dist/tesseract-core.wasm tesseract.wasm
part LICENSE.md tesseract-license.md
cp "$reader/nep.traineddata" "$out/"

# A new version only when something changed, so that phones do not load the same again.
version="$(cd "$out" && find . -maxdepth 1 -type f ! -name sw.js -print0 | sort -z |
    xargs -0 sha256sum | sha256sum | cut -c1-16)"
sed "s/'aujar-notes-dev'/'aujar-notes-$version'/" "$root/apps/aujar-phone/web/sw.js" >"$out/sw.js"

echo "Built in $out"
