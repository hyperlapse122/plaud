// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "Plaud",
    platforms: [.iOS(.v17), .macOS(.v13)],
    products: [
        .library(name: "Plaud", targets: ["Plaud"]),
        .library(name: "PlaudTesting", targets: ["PlaudTesting"]),
    ],
    targets: [
        .binaryTarget(name: "PlaudFFI", url: "https://github.com/hyperlapse122/plaud/releases/download/v0.4.0/PlaudFFI.zip", checksum: "69ff724b3ddb15e91d03de0c39da7f43e2eabefbccb62f75dcd22d1ab2754d27"),
        .target(name: "Plaud", dependencies: ["PlaudFFI"], path: "apple/Sources/Plaud"),
        .binaryTarget(name: "PlaudTestingFFI", url: "https://github.com/hyperlapse122/plaud/releases/download/v0.4.0/PlaudTestingFFI.zip", checksum: "e675ba8e6618cfaeec6608d37ef4f97511c5265bdb20f1d3c409d53bd888887b"),
        .target(name: "PlaudTesting", dependencies: ["Plaud", "PlaudTestingFFI"], path: "apple/Sources/PlaudTesting"),
    ]
)
