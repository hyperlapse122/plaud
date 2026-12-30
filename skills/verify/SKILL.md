---
name: verify
description: Build and verify the native Plaud example apps on Android and iOS.
---

# Native phone verification

Prepare the toolchains listed in the [build guide](../../docs/build.md). From the repository root, build the Android example on a supported Android development host.

```sh
python3 tools/bindings.py android --debug
cd android
./gradlew :app:assembleDebug
```

The APK is at `android/app/build/outputs/apk/debug/app-debug.apk`. On macOS, generate and open the iOS example project from the repository root.

```sh
python3 tools/bindings.py apple --debug
cd apple/Example
xcodegen generate
open PlaudExample.xcodeproj
```

Choose the `PlaudExample` scheme. Select the target device and configure a development signing team for a physical iPhone build. Record build, installation, and app behavior as separate results.

Open the intended target in the T3 Device panel. Install the APK or signed app, then use the bound device command to launch and drive it. Use current accessibility snapshots or screenshots. On a physical phone use the approved account and bound Note Pro. Disable automatic downloads before connecting. Confirm the phone's Bluetooth permissions and close other clients. Enter account credentials through the app and omit account details from evidence.

Choose a journey in the [feature map](features/README.md). Start with sign-in, connection, and status. Create a fresh test recording before verifying download, playback, or sharing. Leave registration, device deletion, unbinding, reset, and firmware changes outside the physical journey. Use the synthetic device for destructive scenarios and fault injection.

For each check, record the platform, build revision, action, observed result, and evidence path. Use PASS after observing the expected result, FAIL for a mismatch, BLOCKED for a missing prerequisite, or NOT TESTED for an unattempted check. Keep screenshots and logs under ignored `.verification/` after removing account details, device identifiers, raw Bluetooth data, and audio. A simulator run records simulator behavior only.
