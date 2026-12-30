#!/usr/bin/env bash
set -euo pipefail
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
url=https://github.com/hyperlapse122/plaud
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

cp -R apple/Consumer "$work/SwiftConsumer"
cd "$work/SwiftConsumer"
cat > Package.swift <<EOF
// swift-tools-version: 5.9
import PackageDescription
let package = Package(
    name: "SwiftConsumer",
    platforms: [.iOS(.v17), .macOS(.v13)],
    dependencies: [.package(url: "$url", exact: "$version")],
    targets: [.executableTarget(name: "Consumer", dependencies: [
        .product(name: "Plaud", package: "plaud"),
        .product(name: "PlaudTesting", package: "plaud"),
    ])]
)
EOF
swift run Consumer
xcodebuild -scheme SwiftConsumer -destination 'generic/platform=iOS Simulator' build
