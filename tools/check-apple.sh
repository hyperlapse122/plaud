#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
output="$PWD/target"
xcrun swift test --package-path apple/HostTesting --scratch-path "$output/host-tests"
xcrun swift test --package-path apple --scratch-path "$output/sdk-tests"
xcrun swift run --package-path apple/Consumer --scratch-path "$output/consumer"
xcodegen generate --spec apple/Example/project.yml
example=(-project apple/Example/PlaudExample.xcodeproj -scheme PlaudExample
  -derivedDataPath "$output/DerivedData")
xcodebuild "${example[@]}" -destination 'generic/platform=iOS' CODE_SIGNING_ALLOWED=NO build
xcodebuild "${example[@]}" -destination 'platform=macOS' CODE_SIGN_IDENTITY=- build
xcodebuild "${example[@]}" -destination 'generic/platform=iOS Simulator' build-for-testing

cd apple
for model in iPhone-16 iPad-Pro-11-inch-M4-8GB; do
  device=$(xcrun simctl create "Plaud-$model" "com.apple.CoreSimulator.SimDeviceType.$model")
  trap 'xcrun simctl delete "$device"' EXIT
  xcodebuild -scheme Plaud-Package -derivedDataPath "$output/DerivedData" \
    -destination "platform=iOS Simulator,id=$device" -parallel-testing-enabled NO test
  xcrun simctl delete "$device"
  trap - EXIT
done
