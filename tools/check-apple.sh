#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
xcrun swift test --package-path apple/HostTesting
xcrun swift test --package-path apple
xcrun swift run --package-path apple/Consumer
xcodegen generate --spec apple/Example/project.yml
xcodebuild -project apple/Example/PlaudExample.xcodeproj -scheme PlaudExample \
  -derivedDataPath "$PWD/target/DerivedData" -destination 'generic/platform=iOS Simulator' \
  build-for-testing
