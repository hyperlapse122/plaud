# Renode execution and transport tests

The unmodified V67585 application boots in Renode, draws its screens, reads its button and checks the signature of a phone. The [V67585 guide](firmware.md) says how to get the file and how to run it. This page explains which parts of the machine are ours.

## Two execution paths

The runner stages a local file in a private temporary directory. It checks the staged size and SHA-256 against the same profile that supplies the board and load address. Callers cannot pass a monitor script. Dropping the runner stops the process and removes the directory. Abrupt process termination can leave temporary files, so use a private system temporary directory.

- `plaud firmware --file <local-path>` boots the file on the V67585 board and serves its radio to test links. Only the exact length and SHA-256 select that board. The V1.7.0 community checksum can explain a rejection but cannot select a board.
- The [opt-in tests](../crates/plaud-firmware/src/renode/probe.rs) compile [our Thumb program](../crates/plaud-firmware/src/renode/probe.s) and run it on a [synthetic Cortex-M4 board](../crates/plaud-firmware/src/renode/probe.repl). The test profile is private to the Rust test binary. Its PL011 UART, GPIO, memory layout and reset vector belong to this experiment. No Plaud device identity, radio stack, authentication, recorder or file service is emulated by the program.

The [guest transport](../crates/plaud-emulator/src/guest.rs) binds a random loopback port and issues a fresh token. It uses the existing WebSocket authentication, socket ownership, connection IDs, MTU checks and notification subscriptions. It creates no model and exposes no model HTTP routes or advertisements. A write acknowledgment only means the input was queued. Each connection has separate bounded queues. Disconnect discards even an unclaimed session. The runtime drives the board outside the server lock.

## V67585 board

The board runs the application from the OTA byte for byte. The package holds no reset ROM, no radio controller and no programs that Renode can run for the two audio processors. We supply those parts, and everything outside the processor is our own model.

| Part | What runs |
| --- | --- |
| Application | The first bank of the OTA, unchanged, on a Cortex-M4F. It owns the user interface, the recording logic, the file system, the settings and the phone protocol. |
| Mask ROM | [Our replacement](../crates/plaud-firmware/rom), written in Rust. It provides the scheduler, heap, timers, C library, AES and the Bluetooth host calls that the application expects at fixed addresses. |
| Peripherals | [C# models](../crates/plaud-firmware/src/renode) of the display, button, charger, battery gauge, vibration motor, clocks, motion sensor, storage and DMA. |
| Radio | The ROM passes GATT events to the host over a link of its own. There is no radio timing, pairing or encryption at the Bluetooth layer. |
| Audio processors | A model of their shared memory. It hands over sound that was encoded in advance. |

The [loader](../crates/plaud-firmware/src/renode/note_pro.rs) reads 21 address and size records at file offsets `0xA8` through `0x1A3`. It checks bounds, overlap and lengths, then places each component in a 16 MiB flash that appears at `0x02000000` and `0x04000000`. See [Realtek UM007 §6.4](https://manuals.plus/m/48e4d4b319d76b705fc50a0a692200e44af2d48c342ecd22c7515a42be06834e.pdf#page=32). The 100 MIPS setting is not a measurement of device speed.

### Boot order

1. The replacement ROM starts at reset, sets up memory, copies the vector table of the application and jumps to its reset entry.
2. The application starts its tasks, formats the empty storage and advertises.
3. The host asks the ROM to call the two functions of the application that store the serial number and the binding state. A factory does this on a real recorder, so the OTA contains neither value.
4. The host resets the processor. Flash and storage keep their contents. The application now reads its serial number and advertises it.
5. The host waits until the opening animation ends, because the application ignores its button until then. It counts this in the time of the board.

A boot takes about 15 seconds on the development host. The clock then runs at about real time. On a busy host both take many times longer. The [server](emulator.md#websocket-transport) therefore sends the time of the board to a connected phone, and the SDK measures its limits in that time. An owner's session on the iOS simulator passed while the board ran at a fifth of real time and answered the start of a recording after six real seconds. The limit of the SDK is four seconds. If the clock of the board stands still for 30 real seconds, the test link reports a lost connection.

### Which answers come from the application

The host never composes a reply for the application. It passes GATT writes in and notifications out. These observations separate the two sides:

- The picture shows the pairing code for a recorder without an owner, and the battery and shortcut marks for one with an owner. The host holds no such pictures.
- Holding the button for 1.2 seconds starts a recording, runs the motor and writes an Ogg Opus file to the storage. The [test](../crates/plaud-firmware/tests/note_pro.rs) finds the packets it played in that file.
- The application verifies the signature of a phone itself. A signature of the right length that Plaud did not make ends the connection, and the log names the failed check.
- The application answers a malformed signature by ending the connection. With only the processor halted, the same write gets no response. A test in [recorder.rs](../crates/plaud-firmware/src/recorder.rs) checks both.
- With the signature of an owner, the application exchanges keys and opens an encrypted session. The [SDK test](../crates/plaud-sdk/tests/firmware.rs) then downloads a recording and finds the packets it played in the playable copy.

### Limits

- **Account check.** Only the Plaud account service can sign a serial number. The test account of the SDK has no signature, so the application ends that connection. The simulation mode of the example apps uses that account, so it shows a lost connection. [Connect as the owner](firmware.md#connect-as-the-owner) to go further. We do not replace the key or skip the check.
- **Sound.** The audio processors do not run. There is no microphone path, noise reduction or level measurement. The waveform moves at a constant level. The application drops the first packets of a recording.
- **Radio.** Wi-Fi, Find My, audio over Bluetooth and radio timing are absent. Our ROM and the host allow one phone at a time. The application did not make that rule. The host acknowledges a connection, an MTU and a write as soon as it has sent them to the board. If the board refuses a connection, the phone sees it end.
- **Power.** The application reads the battery every 30 seconds, so a new level appears late. Sleep states do not save time.
- **ROM coverage.** Of the 254 services that the ROM names, 64 only return a fixed value, without a log line. A call to any other service is logged as `rom: missing` and returns 0. The application continues after one of its own assertions fails, and its log shows the failure. Paths that no test reaches may depend on such a service.
- **Second bank.** Only the first bank runs. The update and the bank switch are not modeled.

### Change the replacement ROM

The build does not need the Thumb target, because the repository contains the built ROM. After a change in `crates/plaud-firmware/rom`, build it again. The compiler version is fixed there, so CI can compare the bytes.

```sh
python3 tools/rom.py
python3 tools/rom.py --check
```

## Reproduce the execution checks

Use Renode 1.17.1 on PATH, Rust with `rust-lld`, and Clang with the Thumb target. The macOS test uses `xcrun clang`. Run from the repository root. These opt-in tests require no device, account or vendor files.

```sh
cargo test --locked -p plaud-firmware synthetic_cpu_changes_gpio -- --ignored
cargo test --locked -p plaud-firmware guest_uart -- --ignored --nocapture
```

The first test checks two isolated starts, PC `0x106`, GPIO changing from 0 to 42 and rejection of a bad board. The second requires a 304-byte program at address 0 with SHA-256 `01a86826d2378abef25c691d64d61fb111a2868cb7dc98abf5ba6fefa4ba72ff`. This digest comes from assembling the linked source locally. The initial stack pointer is `0x20001000` and the reset vector is `0x101`. After 1 ms, PC must be inside the UART polling loop at `0x110` through `0x116`.

1. Generate two distinct random bytes. Connect through the public test SDK, halt the CPU and read back the halt state.
2. Send each challenge through the subscribed GATT link. Check that the runtime received that byte and inject it into UART RX. Advance virtual time by 1 ms. Require zero UART output and unchanged GPIO. The Rust client also requires a 150 ms receive timeout on the still-open connection.
3. Resume the CPU without writing again. Advance another 1 ms. Only the UART transmit stream supplies notification bytes. The guest writes its counter to GPIO and transmits the counter followed by the input byte XOR `0xa5`. Both the test harness and the client check the result.
4. The Rust test reconnects between inputs and repeats the sequence after a cold restart. The counter survives a reconnect and resets on restart. The native clients use two writes on a single connection.

## Run the native test clients

Build the [Kotlin/JVM client](../scripts/verification/renode/kotlin) with a JDK compatible with the repository Gradle wrapper. This generates Kotlin from the host library and needs no Android NDK. Build the [macOS Swift client](../scripts/verification/renode/swift) with the [Apple prerequisites](build.md). It uses the local Swift package. The harness passes the temporary endpoint, token and random challenge on standard input. Use only the test clients you built here.

```sh
scripts/verification/renode/kotlin/build.sh
PLAUD_RENODE_CLIENT="$PWD/scripts/verification/renode/kotlin/build/install/renode-gatt-probe/bin/renode-gatt-probe" \
  cargo test --locked -p plaud-firmware native_test_link -- --ignored --nocapture

python3 tools/bindings.py apple --debug
xcrun swift build --package-path scripts/verification/renode/swift \
  --scratch-path "$PWD/target/verification/renode/swift" -c release
PLAUD_RENODE_CLIENT="$PWD/target/verification/renode/swift/release/renode-gatt-probe" \
  cargo test --locked -p plaud-firmware native_test_link -- --ignored --nocapture
```

For mobile, choose an isolated emulator or simulator on the same host. The [mobile runner](../scripts/verification/renode/mobile.py) selects only the UART test and supplies the temporary endpoint to the platform test runner. Use the serial or UDID of your test device. On a host with a separate ADB server, set `ANDROID_ADB_SERVER_PORT` to its port. A separate iOS device set needs `SIMLOCK_IOS_DEVICE_SET` pointing to that set. Leave other devices untouched.

```sh
python3 tools/bindings.py android --debug
PLAUD_RENODE_ANDROID="$ANDROID_SERIAL" PLAUD_RENODE_CLIENT="$PWD/scripts/verification/renode/mobile.py" \
  cargo test --locked -p plaud-firmware native_test_link -- --ignored --nocapture

# After generating Apple bindings
xcodegen generate --spec apple/Example/project.yml
xcodebuild -project apple/Example/PlaudExample.xcodeproj -scheme PlaudExample \
  -derivedDataPath "$PWD/target/DerivedData" -destination 'generic/platform=iOS Simulator' build-for-testing
PLAUD_RENODE_IOS="$SIMULATOR_UDID" PLAUD_RENODE_CLIENT="$PWD/scripts/verification/renode/mobile.py" \
  cargo test --locked -p plaud-firmware native_test_link -- --ignored --nocapture
```

If no client connects, check the selected destination, installed platform tools and local network permissions. A skipped or failed platform test cannot establish a successful exchange. The harness requires both actual writes and a successful client exit.

## Observed frames

The following runs used a clean checkout of `d8bdbfb` on December 30, 2026 KST with Renode 1.17.1. Hex values will change on rerun. All boots reached PC `0x110`. All halted intervals produced zero bytes. GPIO progressed from 0 to 1 to 2 after resuming.

| Synthetic client | First input → UART output | Second input → UART output |
| --- | --- | --- |
| Rust, cold boot 1 | `ba → 01 1f` | `ff → 02 5a` |
| Rust, cold boot 2 | `70 → 01 d5` | `c2 → 02 67` |
| Kotlin/JVM | `8a → 01 2f` | `7c → 02 d9` |
| macOS Swift | `db → 01 7e` | `fa → 02 5f` |
| Pixel 8 emulator, API 37 | `ce → 01 6b` | `68 → 02 cd` |
| iPhone 17 Pro simulator, iOS 27.3 | `b1 → 01 14` | `d6 → 02 73` |

The [sanitized run record](migration/renode.json) preserves the program digest, PC, halt and resume observations and GPIO values from each run. To reproduce the table of verdicts, run `python3 scripts/verification/matrix.py docs/migration/renode.json`. This command summarizes historical observations. Use the Cargo commands above for a fresh run.

A second run after the binding changes produced these pairs. The CPU halt and GPIO checks passed again. The JVM probe now disables incremental Kotlin compilation for its two source files. Reusing incremental state after replacing the generated bindings produced conflicting declarations on the development host.

| Client | First | Second |
| --- | --- | --- |
| Kotlin/JVM | `a9 → 01 0c` | `96 → 02 33` |
| macOS Swift | `89 → 01 2c` | `b9 → 02 1c` |
| Android API 37 | `cf → 01 6a` | `b9 → 02 1c` |
| iOS 27.3 | `da → 01 7f` | `9b → 02 3e` |

These are diagnostic UART exchanges over the GATT transport. The Android test runs in the test library and the iOS test runs in the example app's test target. Neither exercises a manufacturer protocol session. The [V67585 checks](firmware.md#acceptance-checks) cover the application itself.
