#!/usr/bin/env bash
# Build the Android app: the page of `build-phone.sh` in a window (apps/aujar-phone/android). Only the
# Android SDK with its NDK, and a JDK are needed, no Gradle. The Kotlin compiler is loaded once into target/tools, or taken
# from KOTLIN_HOME.
#
# It is signed with the key in AUJAR_KEYSTORE (with AUJAR_KEYSTORE_PASS and AUJAR_KEY_ALIAS), or else with
# Android's debug key. Android takes an update only when it has the same key as the app it replaces.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
app="$root/apps/aujar-phone/android"
out="$(realpath -m "${1:-$root/target/android}")"
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
platform="$sdk/platforms/android-35/android.jar"
tools="$sdk/build-tools/35.0.0"

for file in "$platform" "$tools/aapt2" "$tools/lib/d8.jar" "$tools/apksigner"; do
    if [ ! -e "$file" ]; then
        echo "$file is missing. With the SDK's own tool:" >&2
        echo "  sdkmanager 'platforms;android-35' 'build-tools;35.0.0'" >&2
        exit 1
    fi
done

# The newest one: it links the program that reads words, and the library that syncs.
ndk="${ANDROID_NDK_HOME:-$(find "$sdk/ndk" -mindepth 1 -maxdepth 1 2>/dev/null | sort -V | tail -1)}"
clang="$(find "$ndk/toolchains/llvm/prebuilt" -path '*/bin/aarch64-linux-android26-clang' 2>/dev/null | head -1)"

if [ -z "$clang" ]; then
    echo "The NDK is missing. With the SDK's own tool: sdkmanager 'ndk;27.2.12479018'" >&2
    exit 1
fi

# Written down here with its checksum, so that every build has the same one.
kotlin=2.5.0
kotlin_sum=eed3e0c994d7588d27f74e80c5623a97118006d78ed2c5bb756af97903815a27
kotlin_home="${KOTLIN_HOME:-$root/target/tools/kotlin-$kotlin/kotlinc}"

if [ ! -e "$kotlin_home/lib/kotlin-compiler.jar" ]; then
    if [ -n "${KOTLIN_HOME:-}" ]; then
        echo "There is no Kotlin compiler in $KOTLIN_HOME" >&2
        exit 1
    fi

    echo "Loading the Kotlin compiler $kotlin (90 MB, only once)" >&2
    into="$(dirname "$kotlin_home")"
    mkdir -p "$into"
    curl -fsSL -o "$into/compiler.zip" \
        "https://github.com/JetBrains/kotlin/releases/download/v$kotlin/kotlin-compiler-$kotlin.zip"
    echo "$kotlin_sum  $into/compiler.zip" | sha256sum --check --quiet
    unzip -qo "$into/compiler.zip" -d "$into"
    rm "${into:?}/compiler.zip"
fi

version="$(sed -n '/^\[workspace\.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' "$root/Cargo.toml")"
IFS=. read -r major minor patch <<<"$version"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$out" "$work"/{assets,res/drawable-nodpi,gen,classes,dex}

"$root/scripts/build-phone.sh" "$work/assets"
# The app needs no service worker: its files are always there.
rm "$work/assets/sw.js" "$work/assets/app.webmanifest"
cp "$work/assets/icon.png" "$work/res/drawable-nodpi/logo.png"

# A program, not a library: Android unpacks only what has such a name. Pages of 16 KB are for newer phones.
# Older processors (32 bits) read with the wasm of the page.
target="${CARGO_TARGET_DIR:-$root/target}"
CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$clang" \
    cargo build --manifest-path "$root/Cargo.toml" --locked -p aujar-ocr --bin aujar-read-words \
    --target aarch64-linux-android --profile phone \
    --config 'target.aarch64-linux-android.rustflags = ["-Clink-arg=-Wl,-z,max-page-size=16384", "-Cstrip=symbols"]'
mkdir -p "$work/lib/arm64-v8a"
cp "$target/aarch64-linux-android/phone/aujar-read-words" "$work/lib/arm64-v8a/libread_words.so"

# What syncs with the computers, also while the app is closed. Not for the older processors: there a computer
# is connected the old way.
CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$clang" \
    cargo build --manifest-path "$root/Cargo.toml" --locked -p aujar-phone-link --lib \
    --target aarch64-linux-android --profile phone \
    --config 'target.aarch64-linux-android.rustflags = ["-Clink-arg=-Wl,-z,max-page-size=16384", "-Cstrip=symbols"]'
cp "$target/aarch64-linux-android/phone/libaujar_phone_link.so" "$work/lib/arm64-v8a/"

"$tools/aapt2" compile --dir "$app/res" -o "$work/res.zip"
"$tools/aapt2" compile --dir "$work/res" -o "$work/logo.zip"
"$tools/aapt2" link -I "$platform" --manifest "$app/AndroidManifest.xml" -A "$work/assets" \
    --min-sdk-version 26 --target-sdk-version 35 --version-name "$version" \
    --version-code "$((major * 10000 + minor * 100 + patch))" ${AUJAR_DEBUG:+--debug-mode} \
    --java "$work/gen" --proguard "$work/keep.txt" -o "$work/app.apk" "$work/res.zip" "$work/logo.zip"

find "$work/gen" -name '*.java' -print0 |
    xargs -0 javac -Xlint:-options -source 17 -target 17 -classpath "$platform" -d "$work/classes"
"$kotlin_home/bin/kotlinc" -Werror -no-reflect -jvm-target 17 -classpath "$platform:$work/classes" \
    -d "$work/kotlin.jar" "$app/src"
jar cMf "$work/numbers.jar" -C "$work/classes" .
# Only what is used of Kotlin's library goes along.
java -cp "$tools/lib/d8.jar" com.android.tools.r8.R8 --release --min-api 26 --lib "$platform" \
    --pg-conf "$work/keep.txt" --pg-conf "$app/keep.txt" --output "$work/dex" \
    "$work/kotlin.jar" "$work/numbers.jar" "$kotlin_home/lib/kotlin-stdlib.jar"
jar uf "$work/app.apk" -C "$work/dex" classes.dex -C "$work" lib
"$tools/zipalign" -f -p 4 "$work/app.apk" "$work/aligned.apk"

if [ -n "${AUJAR_KEYSTORE:-}" ]; then
    : "${AUJAR_KEYSTORE_PASS:?}" "${AUJAR_KEY_ALIAS:?}"
    key=(--ks "$AUJAR_KEYSTORE" --ks-pass env:AUJAR_KEYSTORE_PASS --ks-key-alias "$AUJAR_KEY_ALIAS")
else
    debug="$HOME/.android/debug.keystore"

    if [ ! -e "$debug" ]; then
        mkdir -p "$(dirname "$debug")"
        keytool -genkeypair -keystore "$debug" -storepass android -keypass android -alias androiddebugkey \
            -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=Android Debug,O=Android,C=US"
    fi

    echo "Signed with the debug key: for trying it out, not for giving away." >&2
    key=(--ks "$debug" --ks-pass pass:android --ks-key-alias androiddebugkey)
fi

"$tools/apksigner" sign "${key[@]}" --out "$out/aujar-notes-$version.apk" "$work/aligned.apk"
rm -f "$out/aujar-notes-$version.apk.idsig"
"$tools/apksigner" verify "$out/aujar-notes-$version.apk"
echo "Built $out/aujar-notes-$version.apk"
