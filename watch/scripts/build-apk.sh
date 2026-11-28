#!/usr/bin/env bash
# Builds smplanner-watch-<version>.apk: cargo-ndk for the Rust core, then Gradle builds the Compose app, packs the Rust
# library, the complication services and the bundled watch face package.
# Signing: SMPLANNER_KS, SMPLANNER_KS_PASS, SMPLANNER_KEY_ALIAS, SMPLANNER_KEY_PASS (release), otherwise the Android debug key.
set -euo pipefail
cd "$(dirname "$0")/.."
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/sdk}}"
export ANDROID_HOME="$SDK" ANDROID_SDK_ROOT="$SDK"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/* | sort -V | tail -1)}"
VERSION="$(grep -m1 '^version' Cargo.toml | cut -d'"' -f2)"
[ -f "$HOME/.android/debug.keystore" ] || [ -n "${SMPLANNER_KS:-}" ] || { mkdir -p "$HOME/.android"; keytool -genkeypair -keystore "$HOME/.android/debug.keystore" -storepass android -keypass android -alias androiddebugkey -dname "CN=Android Debug" -keyalg RSA -keysize 2048 -validity 10000 >/dev/null 2>&1; }
# the watch face (a tiny package of its own) travels inside this app and is installed from the app's screens
(cd ../face && python3 -I tools/gen_face.py >/dev/null && bash scripts/build-apk.sh >/dev/null)
mkdir -p app/src/main/assets && cp ../face/smplanner-face-"$VERSION".apk app/src/main/assets/face.apk
rm -rf build/jniLibs smplanner-watch-*.apk
# the Galaxy Watch 4 runs a 32-bit system (armeabi-v7a); newer watches are 64-bit
cargo ndk -t arm64-v8a -t armeabi-v7a -o build/jniLibs build --lib --profile "${PROFILE:-release}"
./gradlew -q :app:assembleRelease -Dorg.gradle.project.android.sdk.dir="$SDK"
cp app/build/outputs/apk/release/app-release.apk "smplanner-watch-$VERSION.apk"
BT="$(ls -d "$SDK"/build-tools/* | sort -V | tail -1)"
"$BT/apksigner" verify "smplanner-watch-$VERSION.apk"
echo "built smplanner-watch-$VERSION.apk ($(du -h "smplanner-watch-$VERSION.apk" | cut -d$'\t' -f1))"
