#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
android/gradlew -p android :sdk:publish :sdk:testDebugUnitTest :testing:publish :host-testing:publish :host-testing:test :app:testDebugUnitTest :testing:assembleDebugAndroidTest :app:assembleDebug :app:assembleDebugAndroidTest
android/gradlew -p android/host-consumer test -PplaudRepository="$PWD/android/build/maven"
android/gradlew -p android/consumer assembleDebug assembleDebugAndroidTest -PplaudRepository="$PWD/android/build/maven"
python3 scripts/verification/mobile/alignment.py
