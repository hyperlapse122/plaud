# Plaud

> [!IMPORTANT]
> All code from this repository has moved to [hyperlapse122/recorders](https://github.com/hyperlapse122/recorders). Please open new issues and pull requests there.

Plaud is an unofficial SDK for the Plaud Note Pro recorder, for Kotlin, Swift, and Rust. It connects over Bluetooth LE, controls recordings, streams live audio, and downloads and verifies local copies. Plaud does not endorse or support this project.

## Install the SDK

Each quickstart starts from an empty project, installs a published release, and runs one small example. You do not need to clone this repository, sign in to Plaud, or own a recorder.

| Language | Start here | What you run |
| --- | --- | --- |
| Kotlin | [Kotlin quickstart](docs/quickstart/kotlin.md) | An Android app |
| Swift | [Swift quickstart](docs/quickstart/swift.md) | A macOS command-line program, with steps for an iOS, iPadOS, or macOS app |
| Rust | [Rust quickstart](docs/quickstart/rust.md) | A command-line program |

### Supported platforms

This table describes release 0.4.0. See [all releases](https://github.com/hyperlapse122/plaud/releases).

| SDK | Platform | Architectures | Bluetooth adapter |
| --- | --- | --- | --- |
| Kotlin | Android 8.0 (API 26) or later | arm64-v8a, armeabi-v7a, x86, x86_64 | Included |
| Swift | iOS 17 and iPadOS 17 or later | arm64 devices, arm64 and x86_64 simulators | Included |
| Swift | macOS 13 or later | arm64 (Apple silicon) | Included |
| Rust | macOS and Linux | Built from source. CI covers macOS arm64 and Linux x86_64. | Not included. You supply the connection. |

The SDK works with a Note Pro that uses protocol v20. The native SDK has run against simulated recorders and [the manufacturer's V67585 application in an emulator](docs/verification.md#what-ran). It has [not been tested with a physical recorder](https://github.com/hyperlapse122/plaud/issues/16). The [earlier physical tests](docs/verification-results.md) used the retired JavaScript SDK.

### Production and testing packages

An app that you ship needs only the production SDK. The testing packages are optional.

| Purpose | Kotlin | Swift |
| --- | --- | --- |
| Production SDK | `dev.h82.plaud:plaud` | `Plaud` |
| Connect an app to a simulated recorder | `dev.h82.plaud:plaud-testing` | `PlaudTesting` |
| Start a simulated recorder from a test on your computer | `dev.h82.plaud:plaud-host-testing`, Apple silicon Macs only | `PlaudHost`, [built from source](apple/HostTesting) |

In Rust, `plaud-sdk` is the only public crate.

## Connect a recorder

You need a physical Note Pro and an authorized Plaud account when you want to find a real recorder, control it, or download its recordings. You do not need them to install the SDK, build an app, or test against a simulated recorder.

Use only accounts and devices that you have permission to manage. The first connection requires an [authorized response key](docs/account.md) and the account service. Store the account data in secure storage. Ask the owner before you register an unbound device. The SDK reads version metadata. It never installs updates or unbinds a recorder. Firmware changes can affect compatibility.

Continue with the [Android](android/README.md#connect-over-bluetooth) or [Apple](apple/README.md#use-the-sdk) integration guide and the [session examples](docs/architecture.md#use-the-native-sdk).

## Work on this repository

You need these guides only to change the SDK or to run its tools.

| Task | Guide |
| --- | --- |
| Build the native libraries and packages from source | [Build guide](docs/build.md) |
| Run the example apps | [Android](android/README.md) and [Apple](apple/README.md) |
| Run a simulated recorder | [Emulator guide](docs/emulator.md) and [hardware panel](tools/HardwarePanel/README.md) |
| Boot a local firmware file | [Firmware guide](docs/firmware.md) and [Renode board](docs/renode.md) |
| Run the tests and check hardware | [Verification](docs/verification.md) |
| Learn how the code is organized | [Architecture](docs/architecture.md), [BLE protocol](docs/protocol.md), and [recording files](docs/recordings.md) |
| Contribute a change | [Contributing](CONTRIBUTING.md) |

The JavaScript SDKs, browser support, and Expo app are retired. The [migration inventory](docs/migration/coverage.md) is a historical record of that change.

Code uses [Apache-2.0](LICENSE) and documentation uses [CC BY 4.0](LICENSE-DOCS). See [NOTICE](NOTICE) and [third-party software](THIRD_PARTY_NOTICES.md).
