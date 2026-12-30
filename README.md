# Plaud

Plaud is an unofficial Rust SDK for the Plaud Note Pro, with Kotlin and Swift bindings. It connects over Bluetooth LE, controls recordings, streams live audio, and downloads and verifies local copies. Plaud does not endorse or support this project.

**For Note Pro protocol v20.** The [earlier physical tests](docs/verification-results.md) used V67585. With the [original update file](docs/firmware.md), the unmodified application boots in Renode on a board and chip ROM that we wrote. It draws its screens, records to a file and refuses a phone without a valid account signature. With an owner's account, the SDK records on it, downloads and deletes. Read what is [ours and what is not](docs/renode.md#v67585-board) and the [verification results](docs/verification.md).

## Start without a recorder

Use stable Rust with Cargo, a C/C++ toolchain, CMake and Python 3.9 or newer. [mise.toml](mise.toml) lists the development tool versions. Ordinary builds and tests need no Plaud account, manufacturer file or physical device.

```sh
cargo test --locked --workspace
cargo run --locked -p plaud-emulator -- serve --port 0
```

The second command starts an isolated model and prints the connection details. Keep the temporary token private. Stop with Ctrl+C. The [emulator guide](docs/emulator.md) covers the CLI, authenticated HTTP, events and WebSocket protocol. An app can also run the model in its own process.

On macOS, run `xcrun swift run --package-path tools/HardwarePanel` in a second terminal. The [hardware panel](tools/HardwarePanel/README.md) lets you press Record, mark highlights, wake the display and change power inputs on the model. Its Firmware tab boots a local file and shows the picture of the application. The two tabs have separate recorders.

## Install from a release

Use the version from a [published tag](https://github.com/hyperlapse122/plaud/releases).
For Rust, add the public crate to `Cargo.toml`. Cargo pins this tag. Edit it to upgrade.
The Rust test and host crates are internal.

```toml
[dependencies]
plaud-sdk = { git = "https://github.com/hyperlapse122/plaud", tag = "v0.4.0" }
```

For Android, set `GITHUB_ACTOR` to your GitHub username and `GITHUB_TOKEN` to
a classic personal access token with `read:packages`. GitHub Packages requires
authentication even for public packages. Add this repository under
`dependencyResolutionManagement.repositories` in `settings.gradle.kts`.

```kotlin
maven {
    url = uri("https://maven.pkg.github.com/hyperlapse122/plaud")
    content { includeGroup("dev.h82.plaud") }
    credentials {
        username = System.getenv("GITHUB_ACTOR")
        password = System.getenv("GITHUB_TOKEN")
    }
}
```

Add `implementation("dev.h82.plaud:plaud:0.4.0")` to the app dependencies.
The JVM host test library runs on Apple silicon Macs only.

For iOS 17, iPadOS 17, and native macOS 13 or later, add this SwiftPM dependency and select
`Plaud` or `PlaudTesting`. SwiftPM downloads the XCFrameworks. The macOS
slice supports Apple silicon. Build `PlaudHost` locally from `apple/HostTesting`.

```swift
.package(url: "https://github.com/hyperlapse122/plaud", exact: "0.4.0")
```

## Build from source

Install the [platform prerequisites](docs/build.md) first. For Android, use JDK 21, Android SDK 36, Build Tools 36.0.0 and NDK 29.0.14206865. For Apple platforms, select Xcode and install XcodeGen. Run these commands at the repository root.

```sh
python3 tools/bindings.py host --debug
# Android on Linux or macOS
python3 tools/bindings.py android --debug
bash tools/check-android.sh
# Apple platforms on macOS
python3 tools/bindings.py apple --debug
bash tools/check-apple.sh
```

Omit `--debug` for optimized native libraries. On a Mac with all targets, run `python3 tools/check-sdk.py --packages` after both checks to scan Maven outputs and create and check the local Swift package archive. Consumers of the built packages need their ordinary platform tools. No binding generator, Rust or Node.js is required on the consumer side.

| Use | Kotlin | Swift |
| --- | --- | --- |
| Production SDK | [Android AAR](android/README.md) `dev.h82.plaud:plaud:0.4.0` | [SwiftPM](apple/README.md) product `Plaud` |
| Run a device model or control a remote one | `dev.h82.plaud:plaud-testing:0.4.0` | `PlaudTesting` |
| Host emulator | [JVM](android/host-testing) `dev.h82.plaud:plaud-host-testing:0.4.0` | [macOS package](apple/HostTesting) `PlaudHost` |
| Example | [Jetpack Compose](android/app) | [SwiftUI](apple/Example) for iOS 17+, iPadOS 17+, and macOS 14+ |

Point Maven at the generated `android/build/maven` repository. For SwiftPM, use the `apple` directory inside the extracted `target/dist/PlaudSwiftPackages.zip`. The independent [Android](android/consumer), [JVM](android/host-consumer) and [Swift](apple/Consumer) projects show the dependency declarations. See [SDK and test examples](docs/architecture.md#use-the-native-sdk).

## Connect an authorized recorder

Use only accounts and devices you have permission to manage. The first connection requires an authorized response key and the account service. Save opaque account data in secure storage. Ask the owner before registering an unbound device. The SDK checks version metadata and never installs updates or unbinds a recorder. Firmware changes can affect compatibility.

- [Accounts and registration](docs/account.md), [BLE protocol](docs/protocol.md), [recording files](docs/recordings.md)
- [Architecture and references](docs/architecture.md), [migration inventory](docs/migration/coverage.md), [decisions](docs/migration/decisions.tsv)
- [Android routes and checks](android/VERIFICATION.md), [Apple routes](apple/MAPPING.md), [Apple checks](apple/VERIFICATION.md)
- [Verification](docs/verification.md), [physical BLE follow-up](https://github.com/hyperlapse122/plaud/issues/16), [contributing](CONTRIBUTING.md)

The former JavaScript SDKs, browser support and Expo app are retired. Code uses [Apache-2.0](LICENSE) and documentation uses [CC BY 4.0](LICENSE-DOCS). See [NOTICE](NOTICE) and [third-party software](THIRD_PARTY_NOTICES.md).
