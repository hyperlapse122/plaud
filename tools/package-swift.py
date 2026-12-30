"""Write the remote Swift manifest and archives for the release commit."""

import hashlib
from pathlib import Path
import shutil
import tomllib

version = tomllib.loads(Path("Cargo.toml").read_text())["workspace"]["package"]["version"]
base = f"https://github.com/hyperlapse122/plaud/releases/download/v{version}"
manifest = """// swift-tools-version: 5.9
import PackageDescription

let package = Package(
    name: "Plaud",
    platforms: [.iOS(.v17), .macOS(.v13)],
    products: [
        .library(name: "Plaud", targets: ["Plaud"]),
        .library(name: "PlaudTesting", targets: ["PlaudTesting"]),
    ],
    targets: [
"""
for module in ("Plaud", "PlaudTesting"):
    ffi = module + "FFI"
    archive = Path(shutil.make_archive(f"target/dist/{ffi}", "zip", "apple/Generated", f"{ffi}.xcframework"))
    checksum = hashlib.sha256(archive.read_bytes()).hexdigest()
    dependencies = '"Plaud", ' if module == "PlaudTesting" else ""
    manifest += f'''        .binaryTarget(name: "{ffi}", url: "{base}/{archive.name}", checksum: "{checksum}"),
        .target(name: "{module}", dependencies: [{dependencies}"{ffi}"], path: "apple/Sources/{module}"),
'''
    shutil.copyfile(f"apple/Generated/{module}/{module}.swift", f"apple/Sources/{module}/Bindings.swift")
Path("Package.swift").write_text(manifest + "    ]\n)\n")
