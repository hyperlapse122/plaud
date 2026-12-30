#!/usr/bin/env python3
"""Check public SDK dependencies and locally built packages."""

import argparse
from pathlib import Path
import plistlib
import subprocess
import sys
import zipfile

ROOT = Path(__file__).resolve().parents[1]
MAVEN = ROOT / "android/build/maven/dev/h82/plaud"
TEST_CRATES = {"plaud-emulator", "plaud-firmware", "plaud-host", "plaud-model", "plaud-testing"}
ABIS = {"arm64-v8a", "armeabi-v7a", "x86", "x86_64"}


def check_dependencies():
    tree = subprocess.check_output(
        ["cargo", "tree", "--locked", "-p", "plaud-sdk", "--edges", "normal,build", "--prefix", "none"],
        cwd=ROOT, text=True,
    )
    crates = {line.split()[0] for line in tree.splitlines() if line}
    forbidden = TEST_CRATES & crates
    required = {"plaud-sdk", "plaud-account", "plaud-library", "plaud-protocol"}
    if forbidden or not required <= crates:
        sys.exit(f"Unexpected SDK dependencies: {sorted(c for c in crates if c.startswith('plaud-'))}")
    print("The public SDK dependency tree excludes the model, host, firmware and test packages.", flush=True)


def inspect_framework(framework, module, library, mobile):
    info = plistlib.loads((framework / "Info.plist").read_bytes())
    platforms = {(item["SupportedPlatform"], item.get("SupportedPlatformVariant")):
                 set(item["SupportedArchitectures"]) for item in info["AvailableLibraries"]}
    if not platforms.get(("macos", None)):
        sys.exit(f"No macOS slice in {framework.name}")
    if mobile and ("arm64" not in platforms.get(("ios", None), set())
                   or not {"arm64", "x86_64"} <= platforms.get(("ios", "simulator"), set())):
        sys.exit(f"Missing iOS slices in {framework.name}")
    expected = {framework / "Info.plist"}
    for item in info["AvailableLibraries"]:
        identifier = item["LibraryIdentifier"]
        if Path(identifier).name != identifier or item["LibraryPath"] != library:
            sys.exit(f"Unexpected library path in {framework.name}")
        slice_dir = framework / identifier
        expected.update((slice_dir / library,
                         slice_dir / "Headers" / module / f"{module}.h",
                         slice_dir / "Headers" / module / "module.modulemap"))
    found = {path for path in framework.rglob("*") if path.is_file() or path.is_symlink()}
    if found != expected or any(path.is_symlink() for path in framework.rglob("*")):
        sys.exit(f"Unexpected files in {framework.name}")
    return expected


def swift_package():
    apple = ROOT / "apple"
    entries = [apple / "Package.swift", apple / "README.md", apple / "HostTesting/Package.swift"]
    entries.extend(ROOT / name for name in ("LICENSE", "LICENSE-DOCS", "NOTICE", "THIRD_PARTY_NOTICES.md"))
    for directory in ("Sources", "Tests", "HostTesting/Tests"):
        entries.extend((apple / directory).rglob("*.swift"))
    for module, library in (("Plaud", "libplaud_sdk.a"), ("PlaudTesting", "libplaud_testing.a")):
        entries.append(apple / "Generated" / module / f"{module}.swift")
        framework = apple / "Generated" / f"{module}FFI.xcframework"
        entries.extend(inspect_framework(framework, module + "FFI", library, mobile=True))
    entries.append(apple / "HostTesting/Generated/PlaudHost.swift")
    framework = apple / "HostTesting/Generated/PlaudHostFFI.xcframework"
    entries.extend(inspect_framework(framework, "PlaudHostFFI", "libplaud_host.a", mobile=False))
    output = ROOT / "target/dist/PlaudSwiftPackages.zip"
    output.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(output, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=1) as archive:
        for path in sorted(entries):
            if path.is_symlink():
                sys.exit("The Swift package must not contain symbolic links.")
            if path.is_file():
                archive.write(path, path.relative_to(ROOT))
            elif not path.is_dir():
                sys.exit(f"Missing package input: {path.relative_to(ROOT)}")
    return output


def maven_packages():
    version = next(line.split('"')[1] for line in (ROOT / "Cargo.toml").read_text().splitlines()
                   if line.startswith("version = "))
    for name, library in (("plaud", "sdk"), ("plaud-testing", "testing")):
        folder = MAVEN / name / version
        path = folder / f"{name}-{version}.aar"
        with zipfile.ZipFile(path) as archive:
            native = {p for p in archive.namelist() if p.endswith(".so")}
            expected = {f"jni/{abi}/libplaud_{library}.so" for abi in ABIS}
            if native != expected or "classes.jar" not in archive.namelist():
                sys.exit(f"Unexpected AAR layout in {path.name}")
        yield path
        yield folder / f"{name}-{version}-sources.jar"
    folder = MAVEN / "plaud-host-testing" / version
    host = folder / f"plaud-host-testing-{version}.jar"
    with zipfile.ZipFile(host) as archive:
        if not any(p.endswith(("/libplaud_host.dylib", "/libplaud_host.so")) for p in archive.namelist()):
            sys.exit("The JVM test package is missing its native library.")
    yield host
    yield folder / f"plaud-host-testing-{version}-sources.jar"


def check_maven_metadata():
    allowed_extensions = {".aar", ".jar", ".module", ".pom", ".xml", ".md5", ".sha1", ".sha256", ".sha512"}
    version = next(line.split('"')[1] for line in (ROOT / "Cargo.toml").read_text().splitlines()
                   if line.startswith("version = "))
    expected = set()
    for name in ("plaud", "plaud-testing", "plaud-host-testing"):
        folder = MAVEN / name / version
        expected.add(folder / f"{name}-{version}-sources.jar")
        expected.add(folder / f"{name}-{version}.{'jar' if name == 'plaud-host-testing' else 'aar'}")
    found = set()
    for file in sorted(MAVEN.rglob("*")):
        if file.is_symlink():
            sys.exit("The Maven repository must not contain symbolic links.")
        if not file.is_file():
            continue
        if file.suffix not in allowed_extensions:
            sys.exit("The Maven repository contains an unexpected file type.")
        if file.suffix in {".aar", ".jar"}:
            if file not in expected:
                sys.exit("The Maven repository contains an unexpected archive.")
            found.add(file)
        else:
            data = str(file.relative_to(MAVEN)).encode() + b"\n" + file.read_bytes()
            subprocess.run([sys.executable, ROOT / "scripts/public-check.py", "--text"],
                           input=data, check=True, stdout=subprocess.DEVNULL)
    if found != expected:
        sys.exit("The Maven repository is missing an expected archive.")
    print("Maven metadata passed the public content check.", flush=True)


def check_archives(artifacts):
    for artifact in artifacts:
        print(f"Checking {artifact.name}", flush=True)
        subprocess.run([sys.executable, ROOT / "scripts/public-check.py", "--archive", artifact], check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--packages", action="store_true", help="inspect the local Maven and Apple packages")
    mode.add_argument("--android-packages", action="store_true", help="inspect the local Maven packages")
    mode.add_argument("--apple-packages", action="store_true", help="inspect the local Swift package archive")
    args = parser.parse_args()
    check_dependencies()
    if args.packages or args.android_packages:
        check_archives(maven_packages())
        check_maven_metadata()
    if args.packages or args.apple_packages:
        check_archives([swift_package()])
