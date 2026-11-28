#!/usr/bin/env bash
# Builds smplanner-face-<version>.apk, the watch face (no code: aapt2 + signing). Same signing rules as the other apps.
# It is bundled into the watch app (watch/scripts/build-apk.sh) and installed from the watch app's own screens.
set -euo pipefail
cd "$(dirname "$0")/.."
SDK="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/sdk}}"
BT="$(ls -d "$SDK"/build-tools/* | sort -V | tail -1)"
JAR="$(ls -d "$SDK"/platforms/android-* | sort -V | head -1)/android.jar"
VERSION="${FACE_VERSION:-$(grep -m1 '^version' ../watch/Cargo.toml | cut -d'"' -f2)}"
CODE="$(echo "$VERSION" | awk -F. '{print $1*10000+$2*100+$3}')"
OUT="smplanner-face-$VERSION.apk"
rm -rf build smplanner-face-*.apk* && mkdir build
"$BT/aapt2" compile --dir res -o build/res.zip
"$BT/aapt2" link -o build/unaligned.apk -I "$JAR" --manifest AndroidManifest.xml --min-sdk-version 33 --target-sdk-version 34 \
  --version-code "$CODE" --version-name "$VERSION" build/res.zip
"$BT/zipalign" -f 4 build/unaligned.apk build/aligned.apk
if [ -n "${SMPLANNER_KS:-}" ]; then
  "$BT/apksigner" sign --ks "$SMPLANNER_KS" --ks-pass "pass:$SMPLANNER_KS_PASS" --ks-key-alias "$SMPLANNER_KEY_ALIAS" --key-pass "pass:$SMPLANNER_KEY_PASS" --out "$OUT" build/aligned.apk
else
  "$BT/apksigner" sign --ks "$HOME/.android/debug.keystore" --ks-pass pass:android --ks-key-alias androiddebugkey --key-pass pass:android --out "$OUT" build/aligned.apk
fi
"$BT/apksigner" verify "$OUT"
echo "built $OUT ($(du -h "$OUT" | cut -f1))"
