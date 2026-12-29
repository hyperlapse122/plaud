#!/usr/bin/env python3
"""Build the Swift and Kotlin bindings and native libraries from this workspace."""

import argparse
from contextlib import contextmanager
from dataclasses import dataclass
import os
from pathlib import Path
import shlex
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory


ROOT = Path(__file__).resolve().parent.parent
TARGET = ROOT / "target"
DIST = TARGET / "dist"
APPLE = ROOT / "apple/Generated"
APPLE_HOST = ROOT / "apple/HostTesting/Generated"
ANDROID_API = 26
NDK_VERSION = "29.0.14206865"
ANDROID_ABIS = {
    "arm64-v8a": ("aarch64-linux-android", "aarch64-linux-android"),
    "armeabi-v7a": ("armv7-linux-androideabi", "armv7a-linux-androideabi"),
    "x86": ("i686-linux-android", "i686-linux-android"),
    "x86_64": ("x86_64-linux-android", "x86_64-linux-android"),
}
IOS_DEVICE = "aarch64-apple-ios"
IOS_SIMULATORS = ("aarch64-apple-ios-sim", "x86_64-apple-ios")
MAC_ARM = "aarch64-apple-darwin"
MAC_INTEL = "x86_64-apple-darwin"


@dataclass(frozen=True)
class Component:
    crate: str
    dist_dir: str
    kotlin_package: str
    swift_module: str

    @property
    def library(self):
        return "lib" + self.crate.replace("-", "_")


SDK = Component("plaud-sdk", "android", "dev.h82.plaud", "Plaud")
TESTING = Component("plaud-testing", "testing", "dev.h82.plaud.testing", "PlaudTesting")
HOST = Component("plaud-host", "host", "dev.h82.plaud.host", "PlaudHost")


def run(*command, env=None, capture=False):
    result = subprocess.run(
        command,
        cwd=ROOT,
        env=env,
        check=True,
        text=True,
        stdout=subprocess.PIPE if capture else None,
    )
    return result.stdout.strip() if capture else None


class Build:
    def __init__(self, debug):
        self.profile = "debug" if debug else "release"
        self.env = {**os.environ, "CARGO_TARGET_DIR": str(TARGET)}
        self.env.pop("CARGO_BUILD_TARGET", None)
        self.env.setdefault("IPHONEOS_DEPLOYMENT_TARGET", "17.0")
        self.env.setdefault("MACOSX_DEPLOYMENT_TARGET", "13.0")

    def cargo(self, crate, target=None, tools=None):
        profile = "debug" if crate == "plaud-bindgen" else self.profile
        args = [] if profile == "debug" else ["--release"]
        # Keep macOS libraries built with a deployment target out of the unqualified Cargo output.
        if target:
            args.extend(["--target", target])
        run("cargo", "build", "--locked", "-p", crate, *args, env={**self.env, **(tools or {})})
        return TARGET / (target or "") / profile

    def generate(self, component, library, language, output):
        run(
            TARGET / "debug/plaud-bindgen", "generate", "--metadata-no-deps", "--no-format",
            "--crate", component.crate.replace("-", "_"), "--language", language,
            "--out-dir", output, library, env=self.env,
        )
        if language == "kotlin":
            package = output.joinpath(*component.kotlin_package.split("."))
            if not list(package.glob("*.kt")):
                raise ValueError(f"UniFFI did not generate Kotlin sources for {component.kotlin_package}.")


def replace_output(source, destination):
    destination.parent.mkdir(parents=True, exist_ok=True)
    if destination.is_dir():
        shutil.rmtree(destination)
    shutil.move(source, destination)


@contextmanager
def output_lock():
    import fcntl

    with (TARGET / ".bindings-output.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        yield


def compiler_env(target, cc, cxx, ar):
    key = target.replace("-", "_")
    return {
        f"CC_{key}": str(cc),
        f"CXX_{key}": str(cxx),
        f"AR_{key}": str(ar),
        f"CARGO_TARGET_{key.upper()}_LINKER": str(cc),
    }


def ndk_tools():
    ndk = os.environ.get("ANDROID_NDK_HOME")
    if not ndk:
        sdk = os.environ.get("ANDROID_HOME") or os.environ.get("ANDROID_SDK_ROOT")
        if sdk:
            ndk = Path(sdk) / "ndk" / NDK_VERSION
    host_tag = {"darwin": "darwin-x86_64", "linux": "linux-x86_64"}[sys.platform]
    if ndk:
        tools = Path(ndk).expanduser().resolve() / "toolchains/llvm/prebuilt" / host_tag / "bin"
        if (tools / "llvm-ar").is_file():
            return tools
    raise ValueError(f"Set ANDROID_NDK_HOME to the installed Android NDK {NDK_VERSION} directory.")


def android(build, tools, arm64_only):
    abi_names = ("arm64-v8a",) if arm64_only else ANDROID_ABIS
    for component in (TESTING, SDK):
        with TemporaryDirectory(dir=TARGET) as directory:
            output = Path(directory) / component.dist_dir
            for abi in abi_names:
                triple, prefix = ANDROID_ABIS[abi]
                cc = tools / f"{prefix}{ANDROID_API}-clang"
                env = compiler_env(triple, cc, cc.with_name(cc.name + "++"), tools / "llvm-ar")
                library = build.cargo(component.crate, triple, env) / (component.library + ".so")
                destination = output / "jniLibs" / abi
                destination.mkdir(parents=True)
                shutil.copyfile(library, destination / library.name)
                if abi == "arm64-v8a":
                    build.generate(component, library, "kotlin", output / "kotlin")
            with output_lock():
                replace_output(output, DIST / component.dist_dir)
        print(f"Generated {component.kotlin_package} in target/dist/{component.dist_dir}.", flush=True)


def ios_tools(target):
    sdk = "iphoneos" if target == IOS_DEVICE else "iphonesimulator"
    cc, cxx, ar = (
        run("xcrun", "--sdk", sdk, "--find", tool, capture=True) for tool in ("clang", "clang++", "ar")
    )
    return compiler_env(target, cc, cxx, ar)


def combine(libraries, destination):
    if len(libraries) == 1:
        shutil.copyfile(libraries[0], destination)
    else:
        run("xcrun", "lipo", "-create", *libraries, "-output", destination)
    return destination


def xcframework(build, component, metadata_library, libraries, output):
    build.generate(component, metadata_library, "swift", output)
    module = component.swift_module
    ffi = module + "FFI"
    headers = output / "headers"
    # Xcode copies headers from every static XCFramework into a shared include directory.
    module_headers = headers / ffi
    module_headers.mkdir(parents=True)
    shutil.copyfile(output / (ffi + ".h"), module_headers / (ffi + ".h"))
    shutil.copyfile(output / (ffi + ".modulemap"), module_headers / "module.modulemap")
    args = []
    for library in libraries:
        args.extend(["-library", library, "-headers", headers])
    framework = output / (ffi + ".xcframework")
    run("xcodebuild", "-create-xcframework", *args, "-output", framework)
    return output / (module + ".swift"), framework


def publish_swift(swift, framework):
    replace_output(framework, APPLE / framework.name)
    swift_dir = APPLE / swift.stem
    swift_dir.mkdir(parents=True, exist_ok=True)
    swift.replace(swift_dir / swift.name)


def apple(build, mac_targets, simulators):
    ios_envs = {target: ios_tools(target) for target in (IOS_DEVICE, *simulators)}
    for component in (TESTING, SDK):
        with TemporaryDirectory(dir=TARGET) as directory:
            output = Path(directory)
            native = [build.cargo(component.crate, target) for target in mac_targets]
            mobile = {
                target: build.cargo(component.crate, target, env) for target, env in ios_envs.items()
            }
            archive = component.library + ".a"
            for platform in ("macos", "simulator"):
                (output / platform).mkdir()
            mac = combine([path / archive for path in native], output / "macos" / archive)
            sim = combine([mobile[target] / archive for target in simulators], output / "simulator" / archive)
            metadata = native[0] / (component.library + ".dylib")
            swift, framework = xcframework(
                build, component, metadata, [mac, mobile[IOS_DEVICE] / archive, sim], output
            )
            with output_lock():
                publish_swift(swift, framework)
        print(f"Generated {component.swift_module} in apple/Generated.", flush=True)


def host(build, mac_targets):
    macos = sys.platform == "darwin"
    built = [build.cargo(HOST.crate, target) for target in mac_targets] if macos else [build.cargo(HOST.crate)]
    with TemporaryDirectory(dir=TARGET) as directory:
        work = Path(directory)
        dist = work / "dist"
        dist.mkdir()
        name = HOST.library + (".dylib" if macos else ".so")
        metadata = built[0] / name
        build.generate(HOST, metadata, "kotlin", dist / "kotlin")
        combine([path / name for path in built], dist / name)
        if macos:
            archive = HOST.library + ".a"
            library = combine([path / archive for path in built], work / archive)
            swift, framework = xcframework(build, HOST, metadata, [library], work)
            swift_package = work / "host-package"
            swift_package.mkdir()
            shutil.copyfile(swift, swift_package / swift.name)
            shutil.copytree(framework, swift_package / framework.name)
        with output_lock():
            if macos:
                publish_swift(swift, framework)
                replace_output(swift_package, APPLE_HOST)
            replace_output(dist, DIST / HOST.dist_dir)
    print("Generated dev.h82.plaud.host in target/dist/host.", flush=True)
    if macos:
        print("Generated PlaudHost in apple/Generated and apple/HostTesting/Generated.", flush=True)


def main():
    parser = argparse.ArgumentParser(
        description=__doc__, allow_abbrev=False,
        epilog="Try `python3 tools/bindings.py all --debug --arm64-only` for a local arm64 build.",
    )
    parser.add_argument(
        "platform", choices=("all", "android", "host", "apple"), default="all", nargs="?",
        help="build everything (default), Android libraries, host test libraries, or Apple SDK and test libraries",
    )
    parser.add_argument("--debug", action="store_true", help="build unoptimized libraries")
    parser.add_argument(
        "--arm64-only", action="store_true",
        help="build only the arm64 Android ABI and arm64 iOS simulator slice in a debug build",
    )
    args = parser.parse_args()
    if args.arm64_only and (not args.debug or args.platform == "host"):
        parser.error("--arm64-only requires --debug and a build that includes Android or iOS.")
    if args.platform in ("all", "apple") and sys.platform != "darwin":
        parser.error("The Apple build requires macOS with Xcode. Use android or host on Linux.")
    if sys.platform not in ("darwin", "linux"):
        parser.error("Run the bindings build on macOS or Linux.")

    build_android = args.platform in ("all", "android")
    build_host = args.platform in ("all", "host")
    build_apple = args.platform in ("all", "apple")
    tools = ndk_tools() if build_android else None
    simulators = IOS_SIMULATORS[:1] if args.arm64_only else IOS_SIMULATORS
    mac_targets = [MAC_ARM]
    if sys.platform == "darwin" and (build_host or build_apple):
        installed = run("rustup", "target", "list", "--installed", capture=True).splitlines()
        if MAC_INTEL in installed:
            mac_targets.append(MAC_INTEL)
        required = [MAC_ARM, IOS_DEVICE, *simulators] if build_apple else [MAC_ARM]
        missing = [target for target in required if target not in installed]
        if missing:
            raise ValueError(f"Install the required Rust targets with `rustup target add {' '.join(missing)}`.")

    build = Build(args.debug)
    print(f"Building Plaud bindings for {args.platform} ({build.profile}).", flush=True)
    build.cargo("plaud-bindgen")
    if build_host:
        host(build, mac_targets)
    if build_android:
        android(build, tools, args.arm64_only)
    if build_apple:
        apple(build, mac_targets, simulators)


if __name__ == "__main__":
    try:
        main()
    except subprocess.CalledProcessError as error:
        command = shlex.join(map(str, error.cmd))
        sys.exit(f"{command} exited with status {error.returncode}.")
    except (OSError, ValueError) as error:
        sys.exit(str(error))
