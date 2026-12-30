#!/usr/bin/env bash
set -euo pipefail
consumer=${1:-all}
case "$consumer" in
  all|rust|swift) ;;
  *) echo "Usage: $0 [rust|swift|all]" >&2; exit 2 ;;
esac
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml)
url=https://github.com/hyperlapse122/plaud
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

if [[ "$consumer" != swift ]]; then
  cargo new --lib "$work/rust-consumer"
  echo "plaud-sdk = { git = \"$url\", tag = \"v$version\" }" >> "$work/rust-consumer/Cargo.toml"
  cargo check --manifest-path "$work/rust-consumer/Cargo.toml"
fi
if [[ "$consumer" == rust ]]; then exit 0; fi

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
