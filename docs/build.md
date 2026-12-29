# Build the native bindings

Run the binding generator from the repository root. It builds the Rust crates
with `Cargo.lock` and generates Swift and Kotlin sources with the workspace's
UniFFI version. The generated files are local build outputs.

## Install the build tools

- Install Python 3.9 or later, Rust with Cargo and rustup, and a C build toolchain
  with CMake.
- For Apple builds, select a full Xcode installation. Install the Rust targets
  for macOS, iOS devices, and iOS simulators.

  ```sh
  rustup target add aarch64-apple-darwin aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
  ```

  Install `x86_64-apple-darwin` as well to include Intel in the macOS libraries.
  The default deployment targets are macOS 13 and iOS 17.
- For Android, install NDK `29.0.14206865` in the Android SDK. Set `ANDROID_HOME`
  or `ANDROID_SDK_ROOT` to the SDK directory, or set `ANDROID_NDK_HOME` to the
  NDK directory. The native build uses Android API 26. Install the Rust targets
  for the four Android ABIs.

  ```sh
  rustup target add aarch64-linux-android armv7-linux-androideabi i686-linux-android x86_64-linux-android
  ```

## Generate the libraries and bindings

On macOS, run `python3 tools/bindings.py` to build all platforms. The command
uses Cargo's release profile by default. For a single package group, use one of
these commands.

| Command | Generated inputs |
| --- | --- |
| `python3 tools/bindings.py android` | `target/dist/android/` for the Android SDK and `target/dist/testing/` for Android test support. Each contains `kotlin/` and `jniLibs/` for `arm64-v8a`, `armeabi-v7a`, `x86`, and `x86_64`. |
| `python3 tools/bindings.py apple` | `apple/Generated/Plaud/` and `apple/Generated/PlaudTesting/` contain Swift sources. `PlaudFFI.xcframework` and `PlaudTestingFFI.xcframework` in `apple/Generated/` contain iOS device, iOS simulator, and macOS slices. |
| `python3 tools/bindings.py host` | `target/dist/host/` contains `kotlin/` and `libplaud_host.dylib` for the JVM test package. `apple/HostTesting/Generated/` contains `PlaudHost.swift` and the macOS `PlaudHostFFI.xcframework`. Copies also appear in `apple/Generated/`. |

On Linux, use `android` or `host`. The Linux host command generates the JVM
test inputs with `libplaud_host.so`.

Use `--debug` for unoptimized libraries. For local mobile development on arm64,
add `--arm64-only` to a debug build. This selects `arm64-v8a` on Android and
arm64 for the iOS simulator. An arm64-only build replaces the generated mobile
outputs for the selected platform. Rebuild without the flag to restore all
slices before handing off the outputs.

```sh
python3 tools/bindings.py android --debug --arm64-only
python3 tools/bindings.py apple --debug --arm64-only
```

## Build the native packages

After generation, build the Android AARs and JVM JAR with Gradle.

```sh
android/gradlew -p android :sdk:assembleRelease :testing:assembleRelease :host-testing:jar
```

Build the Swift packages with the selected Xcode toolchain.

```sh
xcrun swift build --package-path apple
xcrun swift build --package-path apple/HostTesting
```

Run `python3 tools/bindings.py --help` for the available options.
