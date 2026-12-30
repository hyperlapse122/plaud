// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "RenodeGattProbe",
    platforms: [.macOS(.v13)],
    products: [
        .executable(name: "renode-gatt-probe", targets: ["RenodeGattProbe"]),
    ],
    dependencies: [
        .package(path: "../../../../apple"),
    ],
    targets: [
        .executableTarget(
            name: "RenodeGattProbe",
            dependencies: [.product(name: "PlaudTesting", package: "apple")]
        ),
    ]
)
