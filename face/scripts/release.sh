#!/usr/bin/env bash
# Build the APK and publish it on GitHub, where the app's "Update" button finds it.
# Needs `gh` (logged in). Updates install only over an app signed with the same key: keep the key you used
# (~/.android/debug.keystore by default, or SMPLANNER_KS & co., see build-apk.sh).
set -euo pipefail
cd "$(dirname "$0")/.."
VERSION="${FACE_VERSION:-0.2.0}"
FACE_VERSION=$VERSION bash scripts/build-apk.sh
gh release create "face-v$VERSION" "smplanner-face-$VERSION.apk" \
  --title "Smart Planner watch face $VERSION" \
  --notes "The Smart Planner watch face (install on the watch with adb, see the README)."
