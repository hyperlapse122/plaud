# Verify the Apple migration

Run from the repository root after generating the native bindings with `python3 tools/bindings.py apple`. Generate the macOS host package with `python3 tools/bindings.py host` before running its test. On a host with more than one Swift installation, `xcrun swift` selects Xcode's Swift toolchain.

```sh
bash tools/check-apple.sh
```

The script builds the example for a generic iOS device and native macOS. It runs the package tests on the Mac and on temporary iPhone and iPad simulators. Install an iOS runtime that supports iPhone 16 and iPad Pro 11-inch (M4). The script removes each simulator after the test run.

For a hardware check, pair a Note Pro on each platform and download a recording. Relaunch the app offline and play the local copy. On iPad, repeat in a narrow window and rotate the device. On Mac, deny Bluetooth access, grant it in System Settings, then sleep and wake the Mac during a connection. Check whether the app can reconnect and finish a download. Record these results separately from model tests.

The SDK tests use a local model. They cover recording commands, hardware button events, settings, offline copies, verified and confirmed deletion, download, rename, trash, and restoration. The host test starts its own loopback bridge, controls it over HTTP, loses the GATT link, and opens a fresh connection. The standalone consumer links the production Swift SDK from a second package.

To run the iOS unit tests, select an installed simulator destination in Xcode. Keep simulator signing enabled so the app can use its private Keychain access group. The tests exercise a separate Keychain item and decode a downloaded Ogg recording and successive live audio batches through Core Audio. Set the two bridge environment variables in the test action to run the external-bridge case.

Run the [Renode guest test](../docs/renode.md#run-the-native-test-clients) separately. The normal model suite skips that case. Its UART exchange proves transport to a synthetic CPU only.

The [UI test](Example/PlaudExampleUITests/NavigationTests.swift) enters the local model, records, pauses, resumes and stops. It starts playback, renames the copy and exercises both cancel and confirm on the device deletion alert. It also opens the three tabs and Trash. [SessionTests](Example/PlaudExampleTests/SessionTests.swift) presents the picker with an isolated account and injected discovery callbacks. It checks permission recovery, duplicate advertisements and late callbacks after cancellation. The two test targets attach screenshots of the nine routes to the local test result.

```sh
python3 tools/test-mobile.py ios "$SIMULATOR_UDID"
xcrun xcresulttool export attachments --path "$RESULT_BUNDLE" --output-path "$PRIVATE_OUTPUT"
```

Use the result bundle path printed by the test runner. Keep the exported manifest private because Xcode includes simulator identifiers.

## Manual checks

Use [the example launch options](README.md#build-the-apple-example). For visual checks, use both English and Korean and an accessibility Dynamic Type size.

1. From **Welcome**, open **Sign in**, enter incomplete fields, and submit. The form keeps the draft and gives a recovery action. With authorized credentials and response key, complete sign-in and pick a nearby recorder. Deny Bluetooth access, grant it from Settings, and return. Check that discovery resumes.
2. Start the local simulation. In **Recordings**, start, pause, resume, listen live across multiple audio batches, stop listening, and stop recording. Use the simulated record button to start and stop another recording. Check that the timer and list track both workflows.
3. Disable automatic download in **Settings**. Connect the external bridge and add a recording long enough to cancel a transfer. In **Recordings**, start a transfer, stop it, and resume from the partial recording. Turn automatic download on and have the bridge add a recording through its record button. Check that it arrives on the phone when the recording ends.
4. For a downloaded item, play, pause, seek with the slider, skip in both directions, change speed, share, and rename. Move it to trash. Restore it from **Settings** and open it again. Empty the trash only with expendable test copies.
5. In **Device**, check the reported name, battery, storage, serial, and firmware. Change the name, battery mode, beacon, Find My state, and USB policy. Reconnect after resetting Find My. Use **Settings** to check the available firmware version with a real signed-in device.
6. Prepare **Free up the device** after downloading at least one recording. Check that the confirmation counts verified copies and that a downloaded copy remains usable afterward. For a recording without a copy, open the individual delete action and verify that the loss warning appears before confirmation.
7. With the bridge connected, drop the link while the app is active and after returning from the background. Check that it reconnects without affecting downloaded copies. On a physical Note Pro, check CoreBluetooth state restoration, the recorder button, and transfer behavior when the screen locks.
8. Forget a bound recorder and choose it again. Sign out and sign in with the same account. Check that the library belongs to the restored account and that recording files survived the round trip.
