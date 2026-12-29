// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "PlaudConsumer",
    platforms: [.macOS(.v13)],
    dependencies: [.package(path: "..")],
    targets: [.executableTarget(name: "Consumer", dependencies: [.product(name: "Plaud", package: "apple")])]
)
