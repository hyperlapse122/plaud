// swift-tools-version: 5.9
import Foundation
import PackageDescription

let packageDirectory = URL(fileURLWithPath: #filePath).deletingLastPathComponent()
let hostArtifacts = ["Generated/PlaudHost", "Generated/PlaudHostFFI.xcframework"]
let sharedExclusions = [
    "Consumer", "Example", "HostTesting", "Tests",
    "README.md", "MAPPING.md", "VERIFICATION.md",
    "Generated/PlaudFFI.xcframework", "Generated/PlaudTestingFFI.xcframework",
]
let exclusions = (sharedExclusions + hostArtifacts).filter {
    FileManager.default.fileExists(atPath: packageDirectory.appendingPathComponent($0).path)
}

let package = Package(
    name: "Plaud",
    platforms: [.iOS(.v17), .macOS(.v13)],
    products: [
        .library(name: "Plaud", targets: ["Plaud"]),
        .library(name: "PlaudTesting", targets: ["PlaudTesting"]),
    ],
    targets: [
        .binaryTarget(name: "PlaudFFI", path: "Generated/PlaudFFI.xcframework"),
        .binaryTarget(name: "PlaudTestingFFI", path: "Generated/PlaudTestingFFI.xcframework"),
        .target(
            name: "Plaud",
            dependencies: ["PlaudFFI"],
            path: ".",
            exclude: exclusions + ["Sources/PlaudTesting", "Generated/PlaudTesting"],
            sources: ["Sources/Plaud", "Generated/Plaud/Plaud.swift"]
        ),
        .target(
            name: "PlaudTesting",
            dependencies: ["Plaud", "PlaudTestingFFI"],
            path: ".",
            exclude: exclusions + ["Sources/Plaud", "Generated/Plaud"],
            sources: ["Sources/PlaudTesting", "Generated/PlaudTesting/PlaudTesting.swift"]
        ),
        .testTarget(name: "PlaudTests", dependencies: ["Plaud", "PlaudTesting"]),
    ]
)
