# Renode execution and transport tests

**Partial manufacturer execution.** The [V67585 download guide](firmware.md) identifies the local input. Both applications run and stop on the same unmapped fetch before the recorder becomes available. The firmware command opens no bridge and never starts the protocol model.

## Two execution paths

The runner stages a local file in a private temporary directory. It checks the staged size and SHA-256 against the same profile that supplies the board and load address. Callers cannot pass a monitor script. Dropping the runner stops the process and removes the directory. Abrupt process termination can leave temporary files, so use a private system temporary directory.

- `plaud firmware --file <local-path>` selects one compiled V67585 startup profile by length and SHA-256. The V1.7.0 community checksum can explain a rejection but cannot select a board.
- The [opt-in tests](../crates/plaud-firmware/src/renode/probe.rs) compile [our Thumb program](../crates/plaud-firmware/src/renode/probe.s) and run it on a [synthetic Cortex-M4 board](../crates/plaud-firmware/src/renode/probe.repl). The test profile is private to the Rust test binary. Its PL011 UART, GPIO, memory layout and reset vector belong to this experiment. No Plaud device identity, radio stack, authentication, recorder or file service is emulated by the program.

The [guest transport](../crates/plaud-emulator/src/guest.rs) binds a random loopback port and issues a fresh token. It uses the existing WebSocket authentication, socket ownership, connection IDs, MTU checks and notification subscriptions. It creates no model and exposes no model HTTP routes or advertisements. A write acknowledgment only means the input was queued. Each connection has separate bounded queues. Disconnect discards even an unclaimed session. The runtime drives the board outside the server lock.

## V67585 application startup

On December 30, 2026 KST we ran the unchanged [Plaud Note Pro OTA](firmware.md#observed-release-and-integrity) with Renode 1.17.1. Use the downloaded file's actual path.

```sh
export PLAUD_NOTE_PRO_FIRMWARE="$HOME/plaud-firmware/MFOTA_V1.8.1_20261012024324.bin"
cargo build --locked -p plaud-emulator
target/debug/plaud firmware --file "$PLAUD_NOTE_PRO_FIRMWARE"
# The preceding command exits 1. This opt-in regression test checks the observed stop.
cargo test --locked -p plaud-firmware v67585_reaches -- --ignored --nocapture
```

The [loader](../crates/plaud-firmware/src/renode/note_pro.rs) reads 21 address and size records at file offsets `0xA8` through `0x1A3`. Components start at `0x1A4` and end before `0x613A3C`. Each includes a 512-byte MP header. The loader checks bounds, overlap and lengths before placing the contents after each MP header in flash. It leaves the trailing package metadata and the separate Wi-Fi candidate outside the MCU map.

| Checked field | Bank 0 | Bank 1 |
| --- | --- | --- |
| Application file offset after MP header | `0x1D2D0` | `0x38D31C` |
| Application flash base | `0x02062000` | `0x02510000` |
| Vector source file offset | `0x1CC07C` | `0x53BE40` |
| Vector source in flash | `0x02210DAC` | `0x026BEB24` |
| Initial MSP | `0x00418000` | `0x00418000` |
| Thumb reset vector | `0x02063001` | `0x02511001` |
| PC after 10,000 instructions | `0x02063014` | `0x02511014` |
| First unmapped instruction fetch | `0x0004D438` | `0x0004D438` |
| Final instruction counter | 89,486 | 89,486 |

The [board](../crates/plaud-firmware/src/renode/note_pro.repl) models Cortex-M4, NVIC and a 16 MiB flash shared between `0x02000000` and `0x04000000`. See [Realtek UM007 §6.4](https://manuals.plus/m/48e4d4b319d76b705fc50a0a692200e44af2d48c342ecd22c7515a42be06834e.pdf#page=32). The selected CPU, capacity and RAM windows are working assumptions for the RTL8773DO candidate. The 100 MIPS setting makes checkpoints reproducible. It is not a measurement of device speed.

The startup copy records describe vectors, data and executable RAM. The host stages only the `0x370` vector bytes at `0x00200000` and sets VTOR. This supplies an application handoff without running a chip reset ROM. The CPU starts from the image's stack and reset entries, with no code patches or host service stubs. At first, the word at `0x00314000` differs from its source. With the CPU halted, advancing virtual time retires zero instructions and leaves the copy outstanding. After resume, the PC enters the application and the sampled word matches its source by 890 µs of CPU execution. The next interval reports the missing fetch. The first exception also tried to fetch at `0x0000606E`. Each bank runs in a fresh process. The [run record](migration/renode.json) includes only measurements and metadata.

### Why execution stops

The address is outside the mapped application, flash and RAM. We have no verified implementation or function identity for it. [Realtek's SDK guide §4.2](https://www.realmcu.com/img/ipe/zh_638194295631414617.pdf#page=13) places FreeRTOS in chip ROM. The [Quick Start guide](https://manuals.plus/m/0be73fecca12719f62b88d625e3b127d51d8b5bfd22172f6925488b6e079fa3d) describes a link-time ROM symbol library. Symbols do not supply executable instructions. The [OTA manual §8.1.2](https://www.realmcu.com/img/ipd/en_638247794120444333.pdf) excludes system configuration and the boot patch from the illustrated two-bank update. These family documents cannot identify a specific service at this address.

On December 30 the [SDK catalog](https://www.realmcu.com/en/Resources/SDK/RTL8773D-Series) listed v3.14.0.48. The download returned application code 401 and the platform documentation required sign-in. The [tools catalog](https://www.realmcu.com/en/Resources/Tools/RTL8773D-Series) did not identify an executable ROM for this board. We have no verified, authorized source for the matching chip ROM or a documented equivalent. A full boot still needs that dependency, reset configuration and peripheral mappings. The CPU has not reached any verified display, button, haptic, audio, storage or BLE interface. The [interactive hardware model](hardware-model.md) has its own state and cannot answer firmware requests.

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

These are diagnostic UART exchanges over the GATT transport. The Android test runs in the test library and the iOS test runs in the example app's test target. Neither exercises a manufacturer protocol session. The [remaining boot and app criteria](firmware.md#prove-a-firmware-boot-and-native-app-interaction) still apply to this PR.
