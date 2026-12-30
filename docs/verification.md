# Native verification

Use this page to test the SDK from source. To check that a published release works in your project, follow a [quickstart](../README.md#install-the-sdk).

This record separates what ran on December 29–30, 2026 KST from the [earlier physical results](verification-results.md). The [baseline inventory](migration/coverage.md) records the disposition of every old file and test. A test mapping does not imply that the corresponding platform test ran.

## Reproduce the build without a device or account

Use the [build prerequisites](build.md) and a clean checkout. The tests create their own keys, model recordings and temporary folders. These commands need no manufacturer file. The [checks of the V67585 application](firmware.md#acceptance-checks) need one.

```sh
cargo fmt --all --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo build --locked -p plaud-emulator
PLAUD_BINARY="$PWD/target/debug/plaud" cargo test --locked -p plaud-sdk --test cross_bridge cli_sigterm_closes_authenticated_sdk_session -- --ignored
python3 -m unittest discover -s scripts
python3 tools/coverage.py --baseline
python3 scripts/public-check.py --history
python3 tools/check-sdk.py
```

The baseline option requires the original commit in Git. Use `python3 tools/coverage.py` to check the inventories in an archive. The history scan includes every local ref. Run it in an isolated clone of the branch to check the history to be pushed. A local development checkout with private tool snapshots can report extra objects.

On a Mac with Android and Apple tools, generate all bindings and run the native checks. On Linux, generate `host` and `android` separately and run the Android script. Keep signing enabled on the iOS simulator for Keychain access.

```sh
python3 tools/bindings.py all --debug
bash tools/check-android.sh
bash tools/check-apple.sh
python3 tools/check-sdk.py --packages
```

The Android script publishes to the repository-local Maven directory and exercises the independent JVM consumer, compiles the standalone Android app and checks ARM64 ELF load alignment. The Apple script builds the example for iOS and native macOS, runs the Swift consumer on macOS, and tests the SDK on macOS and on iPhone and iPad simulators. The package check inspects every expected AAR and JAR, Maven metadata, Swift sources and XCFramework contents. The Swift ZIP contains the `apple` SDK and `apple/HostTesting` packages. The consumer below resolves the extracted package by relative path.

```sh
scratch="$(mktemp -d)"
unzip -q target/dist/PlaudSwiftPackages.zip -d "$scratch"
mkdir "$scratch/apple/Consumer"
cp -R apple/Consumer/Package.swift apple/Consumer/Sources "$scratch/apple/Consumer/"
xcrun swift run --package-path "$scratch/apple/Consumer"
xcrun swift test --package-path "$scratch/apple/HostTesting"
```

## What ran

| Environment | Result | Observed evidence |
| --- | --- | --- |
| Original checkout | Passed on the pinned revision | 236 package and example cases, 17 repository tooling cases and two verification cases. [Initial failures and setup](verification-results.md). |
| Rust | Passed in an isolated branch checkout | Formatting, Clippy with warnings denied, 164 ordinary tests and dependency isolation. Eleven opt-in tests ran separately on Linux: CLI shutdown, three synthetic Renode tests with the Kotlin/JVM client, six checks of the V67585 application and the test with an owner's account. Two temporary-volume tests ran earlier on macOS. |
| Rust model and host | Passed | CLI, HTTP, SSE, WebSocket, authenticated controls and model state. The explicit SIGTERM test observed a closed active session. The archived browser client also completed the handshake, recorded, paused, resumed, stopped, decrypted a seven-second recording, received three one-second live batches and observed termination on stop. This one-time compatibility check used the archived client outside the checkout. |
| Renode 1.17.1 | Passed for a synthetic program | The GPIO test reached PC 0x106 twice. The separate UART test reached PC 0x110. All four native clients exchanged randomized bytes with a running CPU. Halting the CPU stopped UART output and GPIO changes. [Commands and observed frames](renode.md). |
| V67585 application | Passed | The [local V67585 OTA](firmware.md#observed-release-and-integrity) boots on [our board](renode.md#v67585-board), draws its display, answers the button and charger, stores a recording and advertises. It checks the signature of a phone and closes the connection of the test account. The Android app and the Rust SDK both observed this. [All checks](firmware.md#acceptance-checks). With an owner's account, the SDK also recorded, paused, listened live, listed, downloaded and deleted recordings and reconnected. Both example apps held the same kind of session, from the sign-in to the sign-out. The SDK and these tests count in the time of the board. The iOS session passed three times in a row on a busy Mac, at 0.36, 0.36 and 0.19 of real time. Earlier runs that counted in real time failed there at the start of a recording. The Android session passed twice in a row on Linux while the board tests used the same host. A 440 Hz tone that we played to the board came back from the download at the same pitch and level. |
| Hardware panel | Passed for the model and the V67585 board | Sixteen Swift tests with both opt-ins. One test started a board from the local file, read its display, started a recording with its button, changed the battery and the charger, and stopped the process. The model tests cover authentication and redirect refusal. An earlier check rendered the model view during a paused recording. |
| Kotlin/JVM | Passed | Seventeen Robolectric adapter tests, three app unit tests, one host SDK JUnit test and one independent Maven consumer test. Host instances had separate tokens, status and events. |
| iOS and iPadOS 17+ | Device build passed | The unsigned arm64 example links the SDK. Its device families include iPhone and iPad. No physical device run. |
| macOS 27.4 | Native build and model tests passed | The signed Apple silicon example has sandbox, Bluetooth and outgoing network entitlements. Five SDK tests, two host tests, 15 app unit tests, and the sidebar UI test passed. No physical recorder or sleep/wake test. |
| iOS 27.3 | Simulator passed | iPhone 16 passed five SDK tests, 15 app unit tests, and the recording and tab navigation UI test. |
| iPadOS 27.3 | Simulator passed | iPad Pro 11-inch (M4) passed five SDK tests, 15 app unit tests, and the recording and sidebar navigation UI test. |
| macOS Swift | Passed | Five public SDK tests and two host tests. The independent consumer ran from the extracted archive with just system tools on PATH, and both host tests passed there. |
| Android Emulator | Passed with synthetic accounts and model transport | Pixel 8, API 37, on December 30 after the last changes. Eleven app tests, three recorder integration tests and one independent consumer passed. A fourth recorder test used the separate Renode UART run. Four ARM64 libraries passed the alignment check. |
| Earlier iOS Simulator run | Passed with synthetic accounts and model transport | iPhone 17 Pro, iOS 27.3. Seventeen app and SDK tests passed on December 30 before the multiplatform change. The UART test was skipped in that run and passed separately before. One XCUITest passed. Eight screens have XCUITest captures and the device picker has a hosted SwiftUI capture. |
| Physical Note Pro | Not tested | [Issue 16](https://github.com/hyperlapse122/plaud/issues/16) covers the first hardware BLE check. Connections from iPhone, iPad, and Mac remain unverified. No registration, update, deletion or physical recording was performed. |

The three Apple app runs used a simulated Note Pro. Each skipped four opt-in tests for the external bridge, UART, and firmware. The minimum OS versions are deployment targets. We did not run these tests on the oldest supported systems.

The isolated checkout also passed 17 Python tests. The debug package scan inspected 476 entries in seven archives plus Maven metadata. Both platform builds used locally generated bindings. The Swift consumer and both host tests also ran from the extracted ZIP with only system tools on PATH. The session expiry and file conflict tests used synthetic input.

We matched the 49 cases marked unverified at `c3e1d44` against the [current ledger](migration/coverage.md#reconciliation-of-the-49-previously-unverified-cases). Their 57 distinct destination tests all have passing results. We matched 22 Rust symbols against Cargo output including the macOS disk image tests, 27 Kotlin methods against Gradle XML and eight Swift methods against the simulator log. The check excluded skipped tests. A mapped source case can span several destinations. This comparison measures coverage of those cases, not hardware fidelity.

```sh
# macOS only. Mounts and detaches two kinds of temporary HFS+ volumes.
cargo test --locked -p plaud-library --test library disk_images -- --ignored
# Build the CLI first. Uses a fresh model and an invalid input file.
PLAUD_PANEL_INTEGRATION=1 xcrun swift test --package-path tools/HardwarePanel
# Separate external-file test. Follow the firmware guide and set the local path first.
cargo test --locked -p plaud-firmware --test note_pro -- --ignored
```

The volume tests exercise a full disk during replacement and a case-only rename on both case-sensitive and case-insensitive filesystems. The V67585 tests boot the application from the local file.

Source builds used stable Rust, UniFFI 0.33.0, the four Android ABIs, arm64 iOS device, arm64 and x86_64 iOS simulator, and arm64 and x86_64 macOS libraries. The host ran on Apple silicon. Intel execution, distribution signing, optimized release packages and remote publication were not exercised. The standalone Android debug consumer initially exhausted Gradle's default 512 MiB buffer budget with four ABIs. Giving that project the same 3 GiB heap as the main app allowed the full build to finish.

## Mobile tests and observed screens

Start with an isolated authorized emulator or simulator. Build the CLI and the corresponding native targets first. The project runner opens one loopback server on an allocated port and terminates it after the tests. It passes the temporary endpoint and token to the test process. A host and an app share one model, with one GATT owner. A device isolated from the test runner needs a platform test destination visible to that runner.

```sh
python3 tools/test-mobile.py android "$ANDROID_SERIAL"
python3 tools/test-mobile.py ios "$SIMULATOR_UDID"
python3 tools/test-mobile.py ios "$SIMULATOR_UDID" --recordings 12,95,34
```

With `--firmware`, the same runner connects an app to the [V67585 application](firmware.md#connect-as-the-owner). That test is skipped in the runs above.

On an isolated Simlock host, set `ANDROID_ADB_SERVER_PORT` to the port reported by `simlock config get drivers.android.adbServerPort` before invoking Gradle. This made the leased emulator visible to the project runner. Compose initially resolved Espresso 3.5.0 and failed on API 37 because it called the removed `InputManager.getInstance` method. The app instrumentation target now selects [Espresso 3.7.0](https://developer.android.com/jetpack/androidx/releases/test#espresso-3.7.0). The navigation test then passed, including in the clean clone. Both regular mobile suites skip the synthetic test unless given the probe configuration. The totals above count that test only in the separate [Renode runs](renode.md#run-the-native-test-clients).

The [Android route table](../android/VERIFICATION.md) and [iOS route table](../apple/MAPPING.md) map all nine routes and their actions. See also the [Apple checklist](../apple/VERIFICATION.md). This table records which screens were actually observed.

| Route | Android | iOS |
| --- | --- | --- |
| Welcome | English, local model and remote connection | English and Korean, local model |
| Sign in | Synthetic success, password refusal and offline error | Opened without entering credentials |
| Choose device | Injected discovery, selection, registration consent and permission recovery | Hosted real picker with synthetic owner, permission recovery, duplicate filtering and late callbacks |
| Recordings | Button recording, pause, resume, stop, automatic download, live listening, recovery | Button recording, pause, resume, stop and a 48-second entry. Controller test checked automatic download and recovery. |
| Recording detail | Played, verified copies and checked the renamed copy after device deletion | Played, observed pause control, cancelled then confirmed device deletion, retained playback |
| Device | Opened, inspected status | Opened via tab |
| Rename | Renamed a local copy to Studio take | Edited the title, saved Studio take and checked the detail title |
| Settings | Opened and navigated to Trash | Opened and navigated to Trash |
| Trash | Trashed and restored a local copy | Opened empty state. Controller tested moving and restoring local audio. |

The Android local run produced a 29-second item. The external run used `plaud serve --port 0 --recordings 3,8`. In the [sanitized event log](migration/android-bridge.tsv), sequence 52 reports a button recording, 67 requests live data, 69–71 show live transfer followed by stop, and 100–105 show a completed file transfer. The app downloaded the 39-second item. Changing the model battery and dropping GATT produced disconnect at 141 and a fresh connection at 143. The standalone consumer displayed a verified three-second download. The log contains event types, command IDs, lengths and transitions only.

For an isolated iOS simulator, set `SIMLOCK_IOS_DEVICE_SET` to the expanded path in `drivers.ios.deviceRoot`. Passing the device set name instead of the directory prevented Xcode from resolving the test destination. Keep signing enabled for Keychain. The original detail timeout reproduced in the player. Keeping preparation in one stable SwiftUI row let the UI test complete. The test passed with the short and long host seed configurations. The UI journey creates its own local model. The external bridge test uses the host seed.

The iOS tests also updated and removed an isolated Keychain item, decoded downloaded and live Ogg Opus, observed a button recording, verified the automatic copy, interrupted and resumed a transfer, renamed audio, moved it to trash, restored it and recovered after a forced link drop. Xcode still reported a priority inversion in the test transport and a main-thread responsiveness warning during playback. The model plays synthetic silence. The decoder and UI assertions cannot establish listening quality.

## Compare observations

Use `python3 scripts/verification/matrix.py docs/migration/renode.json .verification/alignment.json` or pass several result files in chronological order. The script writes `.verification/matrix.json` and `.verification/matrix.md`. A result includes environment, feature, status and evidence or a blocking reason. Use `synthetic` for the CPU probe, `model` for protocol simulation and `firmware` only for the manufacturer run. A pass requires evidence. Changed verdicts keep their predecessor. Missing combinations remain untested. Use `--historical` to keep prior runs in different columns. See the [phone](../skills/verify/SKILL.md), [protocol](../skills/verify-protocol/SKILL.md) and [physical](../skills/verify-ble/SKILL.md) guides.

## What has no evidence yet

Nothing in the plan of this PR is open. These parts have no evidence yet:

- **Board limits.** The audio processors, Wi-Fi, Find My and radio timing [are not emulated](renode.md#limits).
- **Physical recorder.** [Issue 16](https://github.com/hyperlapse122/plaud/issues/16) covers Bluetooth against a real Note Pro.
- **System behavior.** Real permission dialogs, external share targets and exhaustive lifecycle and localization behavior remain outside the evidence above.

The [case ledger](migration/tests.tsv) has no unassigned cases.
