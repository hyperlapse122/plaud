# Plaud for Android

The Compose example connects to a Plaud Note Pro over Bluetooth LE. It uses the same Rust SDK as Android Maven consumers. It can also connect to a local simulated recorder or a separately running test bridge.

## Build

Use JDK 17 or newer, Android SDK Platform 36, and Android Build Tools 36.0.0. Set `ANDROID_HOME` to your Android SDK and install an Android NDK for the Rust bindings build. From the repository root, run:

```sh
python3 tools/bindings.py android
python3 tools/bindings.py host
android/gradlew -p android :app:assembleDebug :host-testing:test
```

For a smaller local build on an ARM64 emulator, use `python3 tools/bindings.py android --debug --arm64-only` and add `-PplaudAbi=arm64-v8a` to the APK build. Build all supported ABIs before publishing Android AARs. The generated Kotlin and native outputs under `target/dist` are build inputs. The Gradle projects also accept those inputs from CI.

To try the app without an account, choose **Try with a simulated device**. To connect to a physical Note Pro, choose **Sign in**, enter a Plaud email, password, and response key, then allow Bluetooth and choose the recorder. The app stores the SDK's opaque account data with Android Keystore and uses those credentials for offline reconnects. It does not store the typed password.

To connect to a test bridge, choose **Connect to a test bridge** on the welcome screen. Use the bridge's WebSocket URL ending in `/gatt` and its token. For the Android emulator, use the host alias `10.0.2.2` in place of `127.0.0.1`. Keep the emulator bridge independent of a real recorder or account.

## Use the published artifacts

The SDK AAR, test AAR, and host JAR use group `dev.h82.plaud`. The example app includes the separate test AAR to offer the simulated device. If your app only connects to physical recorders, depend on `plaud` alone.

| Artifact | Type | Main API |
| --- | --- | --- |
| `plaud` | Android AAR | `PlaudClient`, `Gatt`, `AndroidBle` |
| `plaud-testing` | Android AAR | `TestLink`, `TestGatt`, `Bridge` |
| `plaud-host-testing` | JVM JAR with the built host native library | `Emulator` |

The release host JAR includes a native library for macOS arm64. Locally built host JARs include the native library for the machine that built them.

To install from GitHub Packages, set `GITHUB_ACTOR` to your GitHub username and `GITHUB_TOKEN` to a classic personal access token with `read:packages`. GitHub requires a token even for public packages. Set the release version and run either standalone consumer from the repository root:

```sh
repository=https://maven.pkg.github.com/hyperlapse122/plaud
android/gradlew -p android/consumer assembleDebug assembleDebugAndroidTest -PplaudRepository="$repository" -PplaudVersion="$version"
android/gradlew -p android/host-consumer test -PplaudRepository="$repository" -PplaudVersion="$version"
```

Run `android/gradlew -p android :sdk:publish :testing:publish :host-testing:publish` to write the local Maven repository to `android/build/maven`. Both standalone consumers use this repository by default and accept `-PplaudRepository=/absolute/path` for a different local Maven repository.

For Bluetooth integration, check `AndroidBle.availability()`, request `requiredPermissions` at a user action, and collect `scan()` while discovering devices. Cancel collection when scanning ends. `open(nearby)` returns a GATT link after Android discovers the service, negotiates the MTU, and subscribes to notifications. Call `PlaudClient.connect(link, nearby.manufacturerData, allowRegistration)` off the main thread. Obtain explicit consent before passing `true` for an unregistered recorder. Use a fresh GATT link after a disconnect. Call the synchronous client methods on a worker thread, and call `cancel()` and `progress()` concurrently with a download.

See [Verification](VERIFICATION.md) for the route and behavior mapping, the test commands, and the hardware checks.
