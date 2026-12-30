# Swift quickstart

Build a macOS command-line program that opens a Plaud client in an empty directory and checks that it has no saved recorder. The program works offline. It needs no Plaud account and no recorder.

## Prerequisites

- A Mac with Apple silicon and macOS 13 or later.
- Xcode, selected with `xcode-select`. `swift --version` must report Swift 5.9 or later.

SwiftPM downloads the compiled SDK. You do not need Rust or a binding generator.

## Create the project

<!-- run -->
```sh
mkdir -p PlaudQuickstart/Sources/PlaudQuickstart
cd PlaudQuickstart
```

Create `Package.swift`. It names the repository, the exact release, and the `Plaud` product.

<!-- file: Package.swift -->
```swift
// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "PlaudQuickstart",
    platforms: [.macOS(.v13)],
    dependencies: [
        .package(url: "https://github.com/hyperlapse122/plaud", exact: "0.4.0"),
    ],
    targets: [
        .executableTarget(
            name: "PlaudQuickstart",
            dependencies: [.product(name: "Plaud", package: "plaud")]
        ),
    ]
)
```

Create `Sources/PlaudQuickstart/main.swift`.

<!-- file: Sources/PlaudQuickstart/main.swift -->
```swift
import Foundation
import Plaud

let directory = FileManager.default.temporaryDirectory.appendingPathComponent("plaud-quickstart")
try FileManager.default.createDirectory(at: directory, withIntermediateDirectories: true)

let client = PlaudClient(directory: directory.path)
print("Plaud SDK loaded. Saved recorder: \(client.savedSerial() ?? "none")")
```

## Run it

<!-- run -->
```sh
swift run
```

The last line of the output confirms that the SDK loaded:

<!-- output -->
```text
Plaud SDK loaded. Saved recorder: none
```

To update the SDK, change `exact` to a [published release](https://github.com/hyperlapse122/plaud/releases) and build again.

## Add the SDK to an app

In Xcode, choose **File > Add Package Dependencies**, enter `https://github.com/hyperlapse122/plaud`, select **Exact Version**, and add the `Plaud` product to your app target. The app needs iOS 17, iPadOS 17, or macOS 13 as its minimum deployment target.

Each release contains these XCFramework slices:

| Slice | Architectures |
| --- | --- |
| iOS and iPadOS devices | arm64 |
| iOS and iPadOS simulators | arm64, x86_64 |
| macOS | arm64 |

A Mac app that includes the SDK does not build for Intel Macs.

Add the `PlaudTesting` product only when you want to run the app against a simulated recorder. Keep it out of an app that you ship.

## Connect a recorder

You need a physical Note Pro and [an authorized account](../account.md). Follow [Use the SDK](../../apple/README.md#use-the-sdk) for the Bluetooth permission, sign-in, and the connection.
