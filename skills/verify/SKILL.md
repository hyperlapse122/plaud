---
name: verify
description: Verify the Plaud React Native and Lynx example apps on Android and iOS physical phones.
---

# Mobile verification

Run each app on each physical phone with a real Note Pro. Run only one Bluetooth client at a time. Use the simulator only as a separate diagnosis and never count it as physical proof.

## Doctor

From the repository root run:

```sh
node scripts/verification/mobile/verify.mjs doctor
node scripts/verification/mobile/verify.mjs report
```

The report lists untested features for all four combinations. Doctor checks tools, the presence of the account response key and the temporary automatic-download protection. It cannot establish signing, phone pairing, Bluetooth permission or target ownership. Check those on the actual device. The response key belongs in the ignored root `.env.local` or an environment variable. Never print it or capture the sign-in screen with credentials visible.

## Launch

The apps normally start automatic downloads when a device connects. Avoid copying existing recordings in verification builds:

```sh
node scripts/verification/mobile/verify.mjs safety-on
pnpm install --frozen-lockfile
node scripts/verification/mobile/verify.mjs build react-native-android
node scripts/verification/mobile/verify.mjs build react-native-ios
node scripts/verification/mobile/verify.mjs build lynx-android
node scripts/verification/mobile/verify.mjs build lynx-ios
```

Select only the requested build when testing one combination. The protection changes only the startup value and must remain in place while React Native Metro is serving the app. It does not change a stored preference. Do not enable automatic download during a test. For Lynx rebuild the bundle after enabling protection. Never reuse a bundle built before this step. Builds marked PASS show a build succeeded, not device installation or behavior.

Android APKs are at `apps/example-react-native/android/app/build/outputs/apk/debug/app-debug.apk` and `apps/example-lynx/android/app/build/outputs/apk/debug/app-debug.apk`. React Native debug builds require the project's Metro server:

```sh
pnpm --filter @plaud/example-react-native start
```

Use the T3 Device panel tools to identify and open the physical phone and install the appropriate build. For a signed physical iOS Release build set both `PLAUD_IOS_TEAM` and `PLAUD_IOS_UDID` in the environment before running the build helper. The helper enables provisioning updates and selects that device. Without either variable it builds unsigned for generic iOS. Missing signing or trust is BLOCKED. Keep identifiers out of evidence. Use the bound `agent-device` command for app launches, UI input, settings and screenshots. Wait for the welcome screen or the existing account screen, not just process startup.

## Drive

Choose a feature in [the feature map](features/README.md). Use snapshots and accessibility labels before coordinates. On the welcome screen select **Sign in** for real hardware and sign in through the normal user interface. Do not select **Try with a simulated device**. Use an already registered Note Pro and do not select **Register** for an unregistered device. Close other clients, select the device, and wait for **Connected**. Ask the owner to operate the physical button when needed. Test downloads and playback only on recordings created for this run.

Each feature passes only if its action and expected observable result occur on the named app and physical platform. A failed expected result is FAIL. Missing access, an unavailable device, authorization or signing is BLOCKED. A feature not attempted is NOT TESTED. Unsupported functionality is N/A only with a documented reason. Do not delete, reset, unbind, update firmware, empty trash, or free storage. Restore any changed setting to its original value.

## Evidence

Record feature, platform, action, expected and observed state, outcome, and sanitized screenshot or trace path. Keep evidence under ignored `.verification/mobile/`. Redact credentials, device identifiers, recordings and raw Bluetooth logs. Never commit evidence. `report [feature]` creates machine-readable `results.json` and a human-readable `summary.md` with NOT TESTED entries. Update an entry to PASS only after recording real evidence. Build and doctor results have their own feature names and cannot establish E2E success.

## Cleanup and recovery

Disconnect through the app and confirm the next client can connect. Stop only the Metro process started for this run. Preserve evidence. After all builds and Metro runs have stopped, restore the temporary source change:

```sh
node scripts/verification/mobile/verify.mjs safety-off
```

If the helper reports an unexpected source, inspect the change rather than forcing a restore. For Bluetooth denial, allow the permission in phone settings and retry. For an absent device, close competing clients and check power and range. For iOS signing, configure a team and trust the developer on the phone. If recovery needs a destructive action, mark the feature BLOCKED. To keep the feature map current, use `pstack:maintain-verification-skill` when app behavior changes.

## Automated screen checks

Set PLAUD_DRIVER to the absolute executable path returned by device_open. For an explicitly authorized separate physical iOS session, use an executable wrapper pinned to the selected UDID and session. Never pass arbitrary shell text. Open the appropriate bundle first, dev.h82.plaud.example or dev.h82.plaud.example.lynx. On Android forward the Metro port with adb reverse tcp:8081 tcp:8081 and open plaudexample://expo-development-client/?url=http%3A%2F%2F127.0.0.1%3A8081 through the bound driver. Remove only a forward created by this run.

From an authenticated connected screen run:

```sh
scripts/verification/ui.mjs react-native-ios connection
scripts/verification/ui.mjs react-native-ios device
```

Choose the target names from the build commands. Select welcome before login, device on Device, recording on the idle Recordings screen, reconnect or disconnect on Device, and playback only on a newly downloaded test file. Check the new row after recording. If interrupted during recording, stop only that test via the visible Stop control. The helper stores allowlisted actions and observations in .verification/mobile. It cannot read every native view. When the accessibility tree is empty or reports an obscured target, verify the current screenshot before each tap. Lynx can expose offscreen controls with the same label as the active one. Never infer coordinates from an old screen. Cancel any destructive confirmation.

After Android builds run `scripts/verification/mobile/alignment.py` from the root with Python 3. It checks ARM64 ELF load alignment in both debug APKs. Inspect .verification/alignment.json. A nonzero result means a missing APK or an incompatible library. Check the physical OS warning and identify the providing AAR before upgrading. This check does not inspect ZIP alignment or prove runtime support.

Doctor also checks local physical Android and iPhone discovery and the presence of an Apple Development identity. A signed workspace build and installation remain separate checks. Signed outputs live under .verification/ios/{react-native,lynx}/Build/Products/Release-iphoneos. Use the bound driver's install command with the APK or .app path. Run the React Native server with `pnpm --filter @plaud/example-react-native exec expo start --clear --dev-client --localhost --port 8081` after rebuilding the SDK. Never distribute these builds.

For Lynx Android alone run `python3 scripts/verification/mobile/alignment.py --app lynx` and inspect `.verification/alignment-lynx.json`. Also run `"$ANDROID_HOME/build-tools/36.0.0/zipalign" -c -P 16 4 apps/example-lynx/android/app/build/outputs/apk/debug/app-debug.apk`. Record the target page size separately from both packaging checks.
