#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
APP_DIR="$(cd "$SCRIPT_DIR/.." && pwd)"
cd "$APP_DIR"

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
NDK_DIR="$(ls -d "$ANDROID_HOME/ndk/"* | sort -V | tail -n 1)"
export ANDROID_NDK_ROOT="$NDK_DIR"
export ANDROID_NDK_HOME="$NDK_DIR"
TOOLCHAIN="$NDK_DIR/toolchains/llvm/prebuilt/linux-x86_64/bin"
if [ -n "${JAVA_HOME:-}" ] && [ -x "$JAVA_HOME/bin/javac" ]; then
    JAVA_BIN="$JAVA_HOME/bin"
else
    JAVA_BIN="$(dirname "$(find /usr/lib/jvm "$HOME" /opt -maxdepth 5 -type f -name javac 2>/dev/null | sort -V | tail -n 1)")"
fi
BUILD_TOOLS="$ANDROID_HOME/build-tools/34.0.0"
ANDROID_JAR="$ANDROID_HOME/platforms/android-34/android.jar"

export PATH="$TOOLCHAIN:$JAVA_BIN:$PATH"
export CC_aarch64_linux_android="$TOOLCHAIN/aarch64-linux-android24-clang"
export AR_aarch64_linux_android="$TOOLCHAIN/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/aarch64-linux-android24-clang"

# A. Compile Rust Android cdylib
cargo build --release --lib --target aarch64-linux-android

# B. Compile Java Foreground Service and dex into classes.dex
BUILD_DIR="$APP_DIR/target/android-apk-build"
rm -rf "$BUILD_DIR"
mkdir -p "$BUILD_DIR/classes" "$BUILD_DIR/dex"

mapfile -t JAVA_FILES < <(find "$APP_DIR/android/java" -name '*.java' | sort)
"$JAVA_BIN/javac" -source 1.8 -target 1.8 -Xlint:-options -classpath "$ANDROID_JAR" -d "$BUILD_DIR/classes" "${JAVA_FILES[@]}"

mapfile -t CLASS_FILES < <(find "$BUILD_DIR/classes" -name '*.class')
"$BUILD_TOOLS/d8" --min-api 24 --lib "$ANDROID_JAR" --output "$BUILD_DIR/dex" "${CLASS_FILES[@]}"

# C. Compile resources and link base APK with explicit AndroidManifest.xml
VERSION_NAME="$(python3 -c '
import re, pathlib
text = pathlib.Path("Cargo.toml").read_text(encoding="utf-8")
m = re.search(r"^version\s*=\s*\"([0-9]+)\.([0-9]+)\.([0-9]+)\"", text, re.M)
assert m, "Could not parse package version from Cargo.toml"
print(f"{m.group(1)}.{m.group(2)}.{m.group(3)}")
')"
VERSION_CODE="$(python3 -c '
import sys
maj, min_, pat = (int(x) for x in sys.argv[1].split("."))
print(maj * 10000000 + min_ * 100000 + pat * 1000)
' "$VERSION_NAME")"

"$BUILD_TOOLS/aapt2" compile --dir "$APP_DIR/android/res" -o "$BUILD_DIR/res.zip"
"$BUILD_TOOLS/aapt2" link \
    -I "$ANDROID_JAR" \
    --manifest "$APP_DIR/android/AndroidManifest.xml" \
    --min-sdk-version 24 \
    --target-sdk-version 34 \
    --version-code "$VERSION_CODE" \
    --version-name "$VERSION_NAME" \
    -o "$BUILD_DIR/unaligned.apk" \
    "$BUILD_DIR/res.zip"

# D. Package classes.dex and native Rust library into the APK
python3 - "$BUILD_DIR/unaligned.apk" "$BUILD_DIR/dex/classes.dex" "$APP_DIR/target/aarch64-linux-android/release/libobsidian_chat.so" <<'PY'
import sys, zipfile

apk_path, dex_path, so_path = sys.argv[1:4]
with zipfile.ZipFile(apk_path, "a", compression=zipfile.ZIP_DEFLATED) as zf:
    zf.write(dex_path, "classes.dex")
    zf.write(so_path, "lib/arm64-v8a/libobsidian_chat.so")
PY

# E. Zipalign and sign
[ -f "$APP_DIR/release.keystore" ] || {
    echo "ERROR: Missing $APP_DIR/release.keystore" >&2
    exit 1
}
[ -n "${ANDROID_KEYSTORE_PASS:-}" ] && [ -n "${ANDROID_KEY_PASS:-}" ] && [ -n "${ANDROID_KEY_ALIAS:-}" ] || {
    echo "ERROR: Set ANDROID_KEY_ALIAS, ANDROID_KEYSTORE_PASS, and ANDROID_KEY_PASS in the environment." >&2
    exit 1
}
"$BUILD_TOOLS/zipalign" -f 4 "$BUILD_DIR/unaligned.apk" "$BUILD_DIR/aligned.apk"
mkdir -p "$APP_DIR/dist"
"$BUILD_TOOLS/apksigner" sign \
    --ks "$APP_DIR/release.keystore" \
    --ks-key-alias "$ANDROID_KEY_ALIAS" \
    --ks-pass "env:ANDROID_KEYSTORE_PASS" \
    --key-pass "env:ANDROID_KEY_PASS" \
    --v2-signing-enabled true \
    --v3-signing-enabled true \
    --out "$APP_DIR/dist/onyxhub-android-arm64.apk" \
    "$BUILD_DIR/aligned.apk"

# F. Verify APK signature
"$BUILD_TOOLS/apksigner" verify --verbose "$APP_DIR/dist/onyxhub-android-arm64.apk"
