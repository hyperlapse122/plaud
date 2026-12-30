# Native SDK architecture

## Ownership and packages

| Layer | Responsibility | Boundary |
| --- | --- | --- |
| [plaud-protocol](../crates/plaud-protocol) | v20 advertisements, key exchange, commands, response matching, timing and events | One session owns one subscribed byte transport. |
| [plaud-account](../crates/plaud-account) | HTTPS sign-in, approved registration, signature and version metadata | The caller supplies the authorized response key. Regional redirects are restricted. |
| [plaud-library](../crates/plaud-library) | Download offsets, header checks, Ogg Opus conversion, live decoding, indexed storage and deletion checks | One app-private directory per owner, with a lock and a recovery journal. |
| [plaud-sdk](../crates/plaud-sdk) | Client identity, session, recorder transitions, downloads and UniFFI exports | Production entry point. No host or test crates in the normal dependency tree. |
| [Android](../android/sdk) and [Apple](../apple/Sources/Plaud) | BLE availability, discovery, MTU, subscriptions, native GATT callbacks | The app owns permission prompts, Keystore or Keychain, playback, sharing and lifecycle. |
| [plaud-model](../crates/plaud-model) | Stateful device behavior, synthetic recordings, clock and [hardware feedback](hardware-model.md) | Tests and explicit simulation mode only. |
| [plaud-emulator](../crates/plaud-emulator) | CLI, HTTP, SSE, WebSocket GATT and model lifecycle | The serve command runs the model, and the firmware command serves a board from `plaud-firmware`. The [guest bridge](renode.md) shares GATT transport code and accepts output only from its own runtime session. |
| [plaud-firmware](../crates/plaud-firmware) | Local file checks, isolated Renode process control, the V67585 board and its replacement ROM | Only the exact [V67585 update](firmware.md) selects the [board](renode.md#v67585-board). A failed boot never exposes a device session. |
| [plaud-host](../crates/plaud-host) and [plaud-testing](../crates/plaud-testing) | Direct JVM and macOS host control, mobile links and HTTP controls | Tests use a different package from the public client. |
| [plaud-bindgen](../crates/bindgen) | Kotlin and Swift source generation | UniFFI 0.33.0 is pinned once for runtime and generator. [Build guide](build.md). |

The examples explicitly opt into test packages for account-free use. A production app links just the SDK. The test identities are generated in process and are excluded from the saved account format. Simulation uses synthetic Opus silence. It tests transport and playback timing without collecting anyone's audio.

## Use the native SDK

Install the SDK with a [quickstart](../README.md#install-the-sdk) first. Run blocking calls off the UI thread. The examples below take an existing owner session from platform secure storage and a nearby device selected from the native radio. For first sign-in, call `signIn` with the owner's email, password and authorized response key. Store `exportSecrets()` after login and successful connection, and clear the saved value on sign-out. The returned bytes include private material. Do not log them.

### Kotlin

```kotlin
import dev.h82.plaud.*
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

suspend fun connectRecorder(
    client: PlaudClient,
    radio: AndroidBle,
    selected: NearbyNotePro,
    saved: ByteArray
): DeviceStatus = withContext(Dispatchers.IO) {
    client.restoreSecrets(saved)
    val link = radio.open(selected)
    client.connect(link, selected.manufacturerData, allowRegistration = false)
}
```

Create the client with `PlaudClient(context.filesDir.resolve("recordings").absolutePath)`. Check `radio.availability()` and request `radio.requiredPermissions` when the user starts discovery. Cancel collection of `radio.scan()` when leaving the picker. Close the client with `use` or `close()` when its owner goes away.

### Swift

```swift
import Foundation
import Plaud

@MainActor
func connectRecorder(_ client: PlaudClient, radio: BluetoothRadio,
                     selected: NearbyNotePro, saved: Data) async throws -> DeviceStatus {
    try await Task.detached { try client.restoreSecrets(data: saved) }.value
    let link = try await radio.connect(to: selected)
    return try await Task.detached {
        try client.connect(link: link, manufacturerData: selected.manufacturerData,
                           allowRegistration: false)
    }.value
}
```

Create the client with `PlaudClient(directory: folder.path)` in the app's private Application Support directory. Keep one radio, supply a stable restoration identifier, and stop discovery when leaving the picker. Call `disconnect()` before releasing an active client.

Both examples decline registration by default. If the device is unbound, ask the owner first. After approval, open a fresh link and pass `allowRegistration = true`. See [account details](account.md) and the [Android](../android/app/src/main/kotlin/dev/h82/plaud/example/PlaudSession.kt) and [Swift](../apple/Example/PlaudExample/AppModel.swift) session owners.

## Schedule work and handle failures

- A client serializes device commands. Use a worker queue or coroutine dispatcher. Do not reenter a command from a GATT callback. A receive timeout returns no value. An empty byte array means link loss. If you write your own `Gatt`, return a monotonic real clock from `elapsedMs`. The SDK measures its limits with it. In Swift, the protocol already does this. `TestGatt` returns the time of an emulated board. Disconnecting releases the subscription and active transfer. A failed stop acknowledgment cannot prove the recorder stopped sending.
- Poll with a bounded timeout and apply the latest status on the main thread. A recording may start at the device. While recording, retain the last remote list and refresh it when idle. The apps own retry timing, foreground recovery and the automatic download preference. Create a fresh GATT connection after a drop. Stop retrying on account rejection.
- The SDK exposes connection, registration, account, device, local library and cancellation errors. Check `progress()` from another thread. `cancel()` invalidates the current transfer generation. Wait for the transfer to return before replacing it. A later download reopens the durable prefix for the same session and size. The first packet is saved immediately. Larger transfers batch disk writes, so an abrupt exit can require retransmission of the last buffered bytes.
- Automatic synchronization skips local trash and purged entries. A failed file conversion is reported after processing the rest of the list. A connection error or cancellation stops the batch. Use `deletable()` and `deleteFromDevice` for checked cleanup. For a batch use Kotlin `client.deleteVerifiedRecordings(ids)` or Swift `try client.deleteVerifiedRecordings(sessionIds: ids)`. Rust checks every selected copy before the first deletion, then verifies each deletion. A later failure returns `PartialDeletion` with the confirmed IDs, the first unconfirmed ID and a reason. Refresh the list before deciding whether to retry. The explicit-loss API requires separate user confirmation and the exact current size. Never use it as a fallback.
- `monitorLive` delivers each complete, independently playable Ogg Opus batch to `LiveAudio.play` outside the client lock. The callback runs on the caller's thread. Return false to finish or cancel from another thread. Limit queued pages when playback falls behind. `monitor(seconds)` reads a bounded preview. Only one file transfer or live stream can own the link at once.

## Test without hardware

The host SDK creates a separate server per test. Use the port allocated by the OS, and always shut down. The URL and token connect a mobile application and a test controller to one model. Only one phone may own GATT. The second client uses the control API.

In the test package, `Bridge.scan` returns the first supported advertisement as manufacturer data. Its observer reports a temporarily unavailable loopback server while the scan retries within its deadline. See the [Kotlin test](../android/testing/src/androidTest/kotlin/dev/h82/plaud/testing/RecorderIntegrationTest.kt) and [Swift test](../apple/Example/PlaudExampleTests/BridgeAndPlaybackTests.swift). These tests use a model endpoint. To drive the same device from the host, send `press_record`, `press_highlight` or `wake_display` through `command` and inspect the [hardware fields](hardware-model.md#status-contract) in `status()`.

### Kotlin and JUnit

```kotlin
import dev.h82.plaud.host.Emulator
import org.junit.Test

class RecorderTest {
    @Test fun buttonEvent() {
        Emulator("""{"port":0}""").use { host ->
            try {
                host.command("press_record", "{}")
                check(host.events(0uL).contains("press_record"))
            } finally {
                host.shutdown()
            }
        }
    }
}
```

### Swift and XCTest

```swift
import PlaudHost
import XCTest

final class RecorderTests: XCTestCase {
    func testButtonEvent() throws {
        let host = try Emulator(options: #"{"port":0}"#)
        defer { host.shutdown() }
        _ = try host.command(method: "press_record", params: "{}")
        XCTAssertTrue(host.events(since: 0).contains("press_record"))
    }
}
```

On Android, use `client.connectTest(TestGatt(TestLink.remote(url, token)))`. In Swift use `try client.connectTest(link: TestGatt(try TestLink.remote(url: url, token: token)))`. Use `Bridge` for commands and observation. For an in-process model, use `TestLink.local` instead and send controls through that link. See [Android integration tests](../android/testing/src/androidTest/kotlin/dev/h82/plaud/testing/RecorderIntegrationTest.kt), [Swift host tests](../apple/HostTesting/Tests/PlaudHostTests/BridgeTests.swift) and [the iOS app session test](../apple/Example/PlaudExampleTests/SessionTests.swift).

## Reference decisions

- The [baseline tree](https://github.com/hyperlapse122/plaud/tree/9d4f2b61d84ff9d38af77fcf827096d342616b98) establishes v20 framing, owner authorization, recording semantics and known physical limits. The public browser and React Native transports are retired. The Rust decoder carries forward the incremental browser feature. [Inventory and coverage](migration/coverage.md).
- The [Even Realities](https://github.com/hyperlapse122/even-realities) remote exposed no Git refs during inspection. The available local checkout supplied its Cargo manifests, bindings tool, firmware preparation notes, G2 and R1 Renode guides, runtime sources and verification report. Adopt the separate test interface, local image identity checks and requirement to prove that stopping the CPU stops responses. Its peripheral maps, transport and download helpers are specific to those devices. Plaud provides no downloader. See [firmware evidence](firmware.md).
- The [Daangn mobile lab article](https://medium.com/daangn/당근마켓-모바일-실험실-rust로-공유-라이브러리-만들기-f4897a6dcdd5) informed one repository, repeatable binding generation, quick arm64 builds and prebuilt artifacts. A release build optimizes for size with thin LTO and strips debug information. Local artifact size depends on the profile and slice count.
- [Mozilla Application Services](https://github.com/mozilla/application-services/tree/fccfde14ea2d9ff1e5281ac21644a48f9bad9f14) combines Rust components in platform binaries. Its full and iOS Rust manifests and build scripts informed one shared client library per platform with separately linked test libraries. The smaller dependency graph here does not require Mozilla's full distribution tooling.
- The [UniFFI guide](https://mozilla.github.io/uniffi-rs/latest/), [Android library guide](https://developer.android.com/studio/projects/android-library) and [Apple binary framework guide](https://developer.apple.com/documentation/xcode/creating-a-multi-platform-binary-framework-bundle) inform generated bindings, Maven dependency metadata and XCFramework slices. Native builds verified the selected versions. Separate module-map directories avoid a collision when Xcode imports multiple static libraries.
