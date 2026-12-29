# Native verification

The migration is a draft. This record separates what ran on December 29–30, 2026 KST from the [earlier physical results](verification-results.md). The [baseline inventory](migration/coverage.md) records the disposition of every old file and test. A test mapping does not imply that the corresponding platform test ran.

## Reproduce the build without a device or account

Use the [build prerequisites](build.md) and a clean checkout. The tests create their own keys, model recordings and temporary folders. No manufacturer file is required.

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

The Android script publishes to the repository-local Maven directory and exercises the independent JVM consumer, compiles the standalone Android app and checks ARM64 ELF load alignment. The Apple script runs SwiftPM tests and the separate consumer, then builds the iOS app for testing. The package check inspects every expected AAR and JAR, Maven metadata, Swift sources and XCFramework contents. The Swift ZIP contains the `apple` SDK and `apple/HostTesting` packages. The consumer below resolves the extracted package by relative path.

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
| Rust | Passed in a fresh single-branch clone | Formatting, Clippy with warnings denied, 130 ordinary tests and dependency isolation. Four opt-in tests ran separately, including the native guest check with four clients. Protocol tests include advertisement and command bytes, session state, timeouts, encrypted audio fixtures, Ogg CRC, continuation, cancellation and recovery. |
| Rust model and host | Passed | CLI, HTTP, SSE, WebSocket, authenticated controls and model state. The explicit SIGTERM test observed a closed active session. The archived browser client also completed the handshake, recorded, paused, resumed, stopped, decrypted a seven-second recording, received three one-second live batches and observed termination on stop. This one-time compatibility check used the archived client outside the checkout. |
| Renode 1.17.1 | Passed for a synthetic program | The GPIO test reached PC 0x106 twice. The separate UART test reached PC 0x110. All four native clients exchanged randomized bytes with a running CPU. Halting the CPU stopped UART output and GPIO changes. [Commands and observed frames](renode.md). |
| Manufacturer execution | Blocked before load | No authorized standalone release, reference hash, boot map or verified board. No evidence of Plaud CPU execution, peripherals, GATT, recording or transfer from a manufacturer program. |
| Kotlin/JVM | Passed | Two app unit tests, one host SDK JUnit test and one independent Maven consumer test. Host instances had separate tokens, status and events. |
| macOS Swift | Passed | Five public SDK tests and two host tests. The independent consumer ran from the extracted archive with just system tools on PATH, and both host tests passed there. |
| Android Emulator | Partial | The Compose app and separate Maven consumer ran on a Pixel 9 emulator. Four ARM64 libraries passed the alignment check. On a Pixel 8 emulator with API 37, the three recorder tests, one Compose navigation test and one separate Maven consumer test passed. The separate synthetic UART test passed in the test library. |
| iOS Simulator | Partial | Five tests passed with no skips on an iPhone 18 Pro simulator, including a separate authenticated host and the app controller. On iPhone 17 Pro with iOS 27.3 the same five tests passed again, and the synthetic UART test passed in a separate run. Visual coverage was partial. |
| Physical Note Pro | Not tested | [Issue 16](https://github.com/hyperlapse122/plaud/issues/16) covers hardware BLE validation. No owner login, registration, update, deletion or physical recording was performed. |

The clean clone also passed 16 Python tests and the public-content history check. A local package check examined 458 entries in seven archives, plus Maven metadata, with no findings. These checks apply to the generated debug artifacts. Both platform builds and the model and guest suites ran again on the SDK from `d8bdbfb`. The session expiry and file conflict tests ran in Rust with synthetic data.

Clean source builds used Rust 1.99.1, UniFFI 0.33.0, the four Android ABIs, arm64 iOS device, arm64 and x86_64 iOS simulator, and arm64 macOS libraries. The native Rust libraries used the debug profile. Intel macOS, distribution signing, optimized release packages and remote publication were not exercised. The standalone Android debug consumer initially exhausted Gradle's default 512 MiB buffer budget with four ABIs. Giving that project the same 3 GiB heap as the main app allowed the full build to finish.

## Mobile tests and observed screens

Start with an isolated authorized emulator or simulator. Build the CLI and the corresponding native targets first. The project runner opens one loopback server on an allocated port and terminates it after the tests. It passes the temporary endpoint and token to the test process. A host and an app share one model, with one GATT owner. A device isolated from the test runner needs a platform test destination visible to that runner.

```sh
python3 tools/test-mobile.py android "$ANDROID_SERIAL"
python3 tools/test-mobile.py ios "$SIMULATOR_UDID"
python3 tools/test-mobile.py ios "$SIMULATOR_UDID" --recordings 12,95,34
```

On an isolated Simlock host, set `ANDROID_ADB_SERVER_PORT` to the port reported by `simlock config get drivers.android.adbServerPort` before invoking Gradle. This made the leased emulator visible to the project runner. Compose initially resolved Espresso 3.5.0 and failed on API 37 because it called the removed `InputManager.getInstance` method. The app instrumentation target now selects [Espresso 3.7.0](https://developer.android.com/jetpack/androidx/releases/test#espresso-3.7.0). The navigation test then passed, including in the clean clone. Both regular mobile suites skip the synthetic test unless given the probe configuration. The totals above count that test only in the separate [Renode runs](renode.md#run-the-native-test-clients).

The [Android route table](../android/VERIFICATION.md) and [iOS route table](../apple/MAPPING.md) map all nine routes and their actions. See also the [Apple checklist](../apple/VERIFICATION.md). This table records which screens were actually observed.

| Route | Android | iOS |
| --- | --- | --- |
| Welcome | English, local model and remote connection | Korean, local model |
| Sign in | Opened without entering credentials | Opened without entering credentials |
| Choose device | Requires authorized BLE access | Requires authorized BLE access |
| Recordings | Button recording, pause, resume, stop, automatic download, live listening, recovery | Button recording, pause, resume, stop and a 48-second entry. Controller test checked automatic download and recovery. |
| Recording detail | Opened and started playback. Control changed to pause. | Detail navigation timed out in device automation. Core Audio decode tested separately. |
| Device | Opened, inspected status | UI unverified |
| Rename | Renamed a local copy to Studio take | Controller test only |
| Settings | Opened and navigated to Trash | UI unverified |
| Trash | Trashed and restored a local copy | Controller test only |

The Android local run produced a 29-second item. The external run used `plaud serve --port 0 --recordings 3,8`. In the [sanitized event log](migration/android-bridge.tsv), sequence 52 reports a button recording, 67 requests live data, 69–71 show live transfer followed by stop, and 100–105 show a completed file transfer. The app downloaded the 39-second item. Changing the model battery and dropping GATT produced disconnect at 141 and a fresh connection at 143. The standalone consumer displayed a verified three-second download. The log contains event types, command IDs, lengths and transitions only.

For an isolated iOS simulator, set `SIMLOCK_IOS_DEVICE_SET` to the expanded path in `drivers.ios.deviceRoot`. Passing the device set name instead of the directory prevented Xcode from resolving the test destination. The iOS simulator needed a locally signed build for the Keychain test. On the signed build, automated UI snapshots timed out twice while opening detail. The project tests ran separately. They updated and removed an isolated Keychain item, decoded downloaded and live Ogg Opus, observed a button recording, verified the automatic copy, renamed it, moved it to trash, restored it and recovered after a forced link drop. Initial synchronization with 12, 95 and 34 seconds of audio exceeded the test deadline in an earlier build. After batching file writes, all five tests passed with both the short and long seeds. Xcode still reported a priority inversion while waiting on the test transport. The model plays synthetic silence. No listening-quality claim follows from a playback button or a decoder assertion.

## Compare observations

Use `python3 scripts/verification/matrix.py docs/migration/renode.json .verification/alignment.json` or pass several result files in chronological order. The script writes `.verification/matrix.json` and `.verification/matrix.md`. A result includes environment, feature, status and evidence or a blocking reason. Use `synthetic` for the CPU probe, `model` for protocol simulation and `firmware` only for the manufacturer run. A pass requires evidence. Changed verdicts keep their predecessor. Missing combinations remain untested. Use `--historical` to keep prior runs in different columns. See the [phone](../skills/verify/SKILL.md), [protocol](../skills/verify-protocol/SKILL.md) and [physical](../skills/verify-ble/SKILL.md) guides.

## What still blocks review

Follow the [firmware guide](firmware.md) to check the available source, then run the separate [Renode check](renode.md). Missing, empty and unsupported local inputs stop with guidance. The verified profile list is empty. The only supported device simulator today is the explicit Rust model. This PR still requires an authorized build, board and peripherals, observed boot, a bridge driven by manufacturer code, and recording, file transfer, restart and CPU-halt checks on both apps.

Also reconcile the [unverified test rows](migration/tests.tsv) and verify remaining native flows including permission recovery, sharing, sign-out and relaunch. A working model and a compiled screen are insufficient evidence of parity. Keep this PR in Draft until all non-physical acceptance checks pass.
