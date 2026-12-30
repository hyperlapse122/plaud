# Build the SDK from source

Use this guide to change the SDK. To add a published release to an app, follow a
[quickstart](../README.md#install-the-sdk).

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

  Install `x86_64-apple-darwin` as well to include Intel in your local macOS
  libraries. Published releases contain only Apple silicon for macOS.
  The default deployment targets are macOS 13 and iOS 17. The example app also
  needs [XcodeGen](https://github.com/yonaskolb/XcodeGen) and targets macOS 14.
- For Android, install JDK 21, Android SDK Platform 36, Build Tools 36.0.0, and
  NDK `29.0.14206865`. Set `ANDROID_HOME` or `ANDROID_SDK_ROOT` to the SDK directory, or set `ANDROID_NDK_HOME` to the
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

## Release the SDK

Development builds still use `apple/Package.swift`
and the local Maven directory.

We use Knope as a single package because it reads Changesets and updates
`workspace.package.version` directly. Sampo can group unpublished crates with `fixed`, but requires a
package list to keep their bumps together.
Release-plz derives notes from commits, while we want authors to write user-facing
notes in each PR. In a trial, Knope treated a minor change before 1.0 as a
patch. The maintainer therefore chooses the exact version.

1. Include a Markdown file in `.changeset/` with YAML front matter such as
   `default: minor` between two lines of `---`, followed by the release note.
2. Run **Prepare release** on `main`. Enter a version such as `0.4.0-next.0`
   or `0.4.0`. Prereleases retain the change files. The workflow opens a PR
   with the changelog, workspace version, lockfile, README, quickstarts
   and both Gradle consumer versions. It dispatches the commit check and CI explicitly,
   merges the tested head if main has stayed put, then starts main CI and the
   mirror. Enable Actions PR creation in repository settings.
3. After main CI succeeds, run **Publish SDK** on that commit of `main`.
   The workflow checks for successful main CI on the exact commit, then
   runs Rust verification and the Android and Apple release builds in parallel.
   Both platform builds use macOS arm64 and scan their packages before uploading
   them as workflow artifacts. The packaging job checks the source and both
   sets of packages together, then creates and scans the two XCFramework ZIPs.
   These scans require the repository's public-content check secret.
   The publish job adds the root manifest, checksums and generated Swift
   sources in a child commit reachable through the version tag only.
   It publishes the ZIPs on GitHub Releases and the checked Maven files
   on GitHub Packages. The host JAR contains only the runner's macOS arm64
   library. After publishing, separate jobs build the Swift tag
   consumer and the Android registry consumers, and run each quickstart page
   in an empty project.
4. If publishing or installation fails, choose **Re-run failed jobs** on the
   same run. Publishing reuses the artifact from the successful packaging job,
   and consumer retries use the existing release. Never move a published tag
   or replace different bytes under the same version. For a code change
   after publication, prepare a new version.

To retest a published version after fixing a consumer check, run **Verify
published SDK** on a branch whose workspace version matches the release.
The jobs install from GitHub Packages and the Git tag in parallel.
They have read access only and cannot republish the packages.

To run one quickstart page yourself, pass its language. The command creates the
project in a temporary directory, runs every step on the page, and checks the
output. The Kotlin page needs a connected device and a GitHub token.

```sh
python3 tools/check-quickstart.py rust
```
