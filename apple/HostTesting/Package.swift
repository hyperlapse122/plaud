// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "PlaudHost",
    platforms: [.macOS(.v13)],
    products: [.library(name: "PlaudHost", targets: ["PlaudHost"])],
    dependencies: [.package(path: "..")],
    targets: [
        .binaryTarget(name: "PlaudHostFFI", path: "Generated/PlaudHostFFI.xcframework"),
        .target(
            name: "PlaudHost",
            dependencies: ["PlaudHostFFI"],
            path: "Generated",
            exclude: ["PlaudHostFFI.xcframework"],
            sources: ["PlaudHost.swift"]
        ),
        .testTarget(name: "PlaudHostTests", dependencies: ["PlaudHost", .product(name: "Plaud", package: "apple"), .product(name: "PlaudTesting", package: "apple")]),
    ]
)
