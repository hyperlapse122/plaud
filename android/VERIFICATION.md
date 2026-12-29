# Verify the Android migration

## Build and test

Run these commands from the repository root after generating the Android and host bindings with [the build commands](README.md).

```sh
android/gradlew -p android :sdk:testDebugUnitTest :app:testDebugUnitTest :host-testing:test
android/gradlew -p android :sdk:publish :testing:publish :host-testing:publish
android/gradlew -p android/host-consumer test
android/gradlew -p android/consumer assembleDebug assembleDebugAndroidTest
android/gradlew -p android :app:assembleDebug :app:assembleDebugAndroidTest :testing:assembleDebugAndroidTest
```

The standalone projects resolve only published Maven coordinates. The host consumer loads the published native library and starts a loopback emulator. The Android consumer instrumentation test connects the published SDK AAR to the published test AAR.

With an authorized Android device available, run the app, test library, and consumer instrumentation suites:

```sh
android/gradlew -p android :app:connectedDebugAndroidTest :testing:connectedDebugAndroidTest
android/gradlew -p android/consumer connectedDebugAndroidTest
```

The bridge test skips when no bridge arguments are supplied. Start a fresh host emulator and pass its endpoint and token to the test runner as `gattUrl` and `gattToken`. Use `ws://10.0.2.2:PORT/gatt` for an Android emulator. It exercises the HTTP control API and the WebSocket GATT transport against the same host model.

The [Renode probe](../docs/renode.md#run-the-native-test-clients) uses its own instrumentation arguments and an isolated guest. It is skipped during model tests. On API 37 use the declared Espresso 3.7.0 dependency in the app test target.

The SDK test task uses Robolectric and controlled Bluetooth callbacks. The [owner instrumentation suite](app/src/androidTest/kotlin/dev/h82/plaud/example/OwnerSessionTest.kt) provides an isolated account store, synthetic discovery and a model GATT connection. It drives the real Compose screens through sign-in, registration consent, recovery and transfer. It never submits credentials to an account server. Run these tests alongside the independent [navigation suite](app/src/androidTest/kotlin/dev/h82/plaud/example/ExampleNavigationTest.kt).

## Screen mapping

| Legacy route | Compose screen | Actions and outcomes |
| --- | --- | --- |
| `/welcome` | Welcome | Open sign-in, start the local simulated recorder, or connect to a host test bridge. |
| `/sign-in` | Sign in | Enter email, password, and response key. Reveal or hide sensitive fields, return to Welcome, check feedback, and continue to device selection. |
| `/choose-device` | Choose your Note Pro | Grant or recover Bluetooth access, scan again, select a recorder, explicitly approve registration when required, and sign out. |
| `/` | Recordings | Connect or retry, record, pause, resume, stop, follow recorder button events, start or stop live listening, refresh the list, download all, stop downloading, and open a recording. |
| `/recording/[id]` | Recording | Download or resume, play and pause, seek, skip 15 seconds, change speed, share, rename, move a local copy to trash, or confirm removal from the recorder. |
| `/device` | Device | Connect, disconnect, retry, refresh, read battery, storage, firmware and serial number, change the name or battery mode, configure Find My, toggle the beacon, and set USB disk mode. |
| `/settings` | Settings | Toggle automatic downloads, open Trash, free verified storage on the recorder, check the latest firmware version, choose another recorder, sign out, or leave simulation. |
| `/trash` | Trash | Restore a recording or confirm emptying Trash. The recorder's copies can be downloaded again. |
| `/rename` | Rename | Edit the selected recording title or recorder name, save, or cancel. |

The app uses system light and dark colors. Android selects the English or Korean resource set from the app locale.

## Behavior checks

| Behavior | Verification |
| --- | --- |
| Protocol advertisements, GATT setup, and permissions | Connect to a physical Note Pro. Confirm it appears once, rejects a denied permission, and recovers after enabling Bluetooth or granting access in Settings. Repeat after taking the recorder out of range. |
| Account and registration | Check a rejected login, sign in with an authorized account, confirm first-time registration on an unbound recorder, then relaunch offline. Reconnect to the saved serial. Sign out and confirm that reconnect requires a new sign-in and that stored recording files remain on the phone. |
| Foreground and background lifecycle | Connect and put the app in the background. Start and stop a recording with the recorder's hardware button, then reopen the app. Confirm the finished recording appears. Turn Bluetooth off and back on while the app is visible and verify reconnect or permission guidance. |
| Recorder actions and launch without an account | Run `ExampleNavigationTest` and `RecorderIntegrationTest.localRecorderReportsButtonEventsAndPreservesVerifiedCopies`. |
| Live listening | Start a recording, start live listening, wait for incoming audio, and stop listening without stopping the recording. Repeat and stop the recording while listening. The local bridge test checks that consecutive native batches are playable Ogg streams. |
| Playback and sharing | Download a recording, play it, seek, change speed, background the app, and pause it with system media controls. Reopen the detail screen and share through an installed share target. |
| File operations and storage safety | `RecorderIntegrationTest` checks rejected deletion without a copy, verification after download, rename, trash, restore, and purge. In the app, check the single-recording confirmation separately from **Free up the device**. |
| Resumable transfers and progress | Run `RecorderIntegrationTest.cancelledDownloadKeepsItsPartialCopyAndResumes`. While a large download runs in the app, verify that the transfer reports progress, cancel it, then resume the partial copy. |
| External bridge and reconnect | Run `RecorderIntegrationTest.externalBridgeReportsChangesAndReconnectsWithANewGattLink` with the host arguments. |
| Firmware lookup | Check the installed version on a connected physical recorder. Tap **Check for a firmware update** and verify the available or current version message. |
| Large text, Korean, and TalkBack | Set Korean as the app locale and increase system font size. Verify that forms, confirmations, settings, and playback controls remain readable and reachable. Navigate the app with TalkBack. |

Physical-device, account, Bluetooth recovery, external bridge, playback output, and assistive-technology checks require a runtime environment. A successful Gradle assembly only verifies compilation and packaging.
