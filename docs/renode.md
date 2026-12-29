# Renode execution and transport tests

**Manufacturer boot is blocked before load.** The [firmware guide](firmware.md) tracks sources, versions and the missing board evidence. The production command rejects every unverified input, including the program used below. It never starts the protocol model.

## Two execution paths

The runner stages a local file in a private temporary directory. It checks the staged size and SHA-256 against the same profile that supplies the board and load address. Callers cannot pass a monitor script. Dropping the runner stops the process and removes the directory. Abrupt process termination can leave temporary files, so use a private system temporary directory.

- `plaud firmware --file <local-path>` uses only the compiled release list. It is empty. A community checksum can clarify a rejection but cannot select a board.
- The [opt-in tests](../crates/plaud-firmware/src/renode/probe.rs) compile [our Thumb program](../crates/plaud-firmware/src/renode/probe.s) and run it on a [synthetic Cortex-M4 board](../crates/plaud-firmware/src/renode/probe.repl). The test profile is private to the Rust test binary. Its PL011 UART, GPIO, memory layout and reset vector belong to this experiment. No Plaud device identity, radio stack, authentication, recorder or file service is emulated by the program.

The [guest transport](../crates/plaud-emulator/src/guest.rs) binds a random loopback port and issues a fresh token. It uses the existing WebSocket authentication, socket ownership, connection IDs, MTU checks and notification subscriptions. It creates no model and exposes no model HTTP routes or advertisements. A write acknowledgment only means the input was queued. Each connection has separate bounded queues. Disconnect discards even an unclaimed session. The runtime drives the board outside the server lock.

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

These are diagnostic UART exchanges over the GATT transport. The Android test runs in the test library and the iOS test runs in the example app's test target. Neither exercises a manufacturer protocol session. The [remaining boot and app criteria](firmware.md#prove-a-firmware-boot-and-native-app-interaction) still apply to this PR.
