// swift-tools-version: 6.0

import PackageDescription

let package = Package(
    name: "HardwarePanel",
    platforms: [.macOS(.v14)],
    targets: [
        .executableTarget(name: "HardwarePanel"),
        .testTarget(name: "HardwarePanelTests", dependencies: ["HardwarePanel"]),
    ]
)
