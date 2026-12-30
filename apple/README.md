# Plaud on Apple platforms

To add the SDK to your own app, follow the [Swift quickstart](../docs/quickstart/swift.md). This page covers Bluetooth integration, the package built from source, and the example app.

The Swift package contains the `Plaud` SDK for iOS 17, iPadOS 17, and native macOS 13 or later. The separate `PlaudTesting` product connects the SDK to a local simulated Note Pro or an external test bridge. The macOS-only [host testing package](HostTesting/Package.swift) starts and controls an external model.

## Use the SDK

1. Create a `PlaudClient` with an app-private directory.
2. Restore its opaque account data from the Keychain or sign in with an authorized response key.
3. Use `BluetoothRadio` on the main actor to find a Note Pro and connect. The radio calls back when permission or Bluetooth power changes. Declare the Bluetooth usage description before requesting access.
4. Pass the resulting `BluetoothGatt` and the device's manufacturer data to the client on a worker queue. CoreBluetooth negotiates ATT MTU. The adapter checks the write limit and waits for notification subscription to succeed.
5. Save new opaque account data after sign-in and again after connecting. Poll recorder events on your worker queue. Run `progress()` and `cancel()` on a separate queue to observe or stop a blocking download.

Use the new GATT object after reconnecting. Keep the client if the app still has the same library and account. For Bluetooth restoration on iOS, set a stable restoration identifier and declare `bluetooth-central` in the app's background modes. Pass the saved device identifier and its manufacturer data when resuming a search.

## Build the package from source

From the repository root, run `python3 tools/bindings.py apple` to generate the SDK and test companion. These outputs are enough for the SDK package, standalone consumer, and example app. Run `python3 tools/bindings.py host` if you also need the macOS host package. See the [bindings command](../tools/bindings.py) for build variants.

To use the local build, add the `apple` directory as a SwiftPM dependency and select the `Plaud` product. See the [SwiftPM consumer](Consumer/Package.swift) for a minimal declaration.

## Build the Apple example

The example requires iOS or iPadOS 17 or macOS 14 because it uses Observation. Select an iPhone, iPad, or My Mac in the PlaudExample scheme. The iPhone uses tabs. On iPad and Mac, a sidebar switches between Recordings, Device, and Settings.

The Mac app runs in the App Sandbox with Bluetooth and outgoing network access. It starts a new Bluetooth search without an iOS restoration identifier and retries a pending connection on wake. It does not request iOS background execution time.

The example stores recordings under `Library/Application Support/Plaud` inside its app container. On iPhone and iPad, the directory requests protection until the first unlock after startup. On Mac, the app uses the sandbox container and the default filesystem permissions.

Run these commands from the repository root after generating the Apple bindings.

```sh
xcodegen generate --spec apple/Example/project.yml
xcodebuild -project apple/Example/PlaudExample.xcodeproj -scheme PlaudExample \
  -derivedDataPath "$PWD/target/DerivedData" -destination 'generic/platform=iOS Simulator' CODE_SIGN_IDENTITY=- build
```

Open the generated project to run the app in Xcode. **Try with a simulated device** opens the example without a Plaud account. It uses sample recordings and adds a simulated hardware record button. For account sign-in, enter the authorized response key in the **Response key** field. Keep simulator signing enabled so the app can access its private Keychain. The example stores the returned session in the Keychain and supports English and Korean.

For a separate emulator process, pass `PLAUD_TEST_GATT_URL` and `PLAUD_TEST_TOKEN` as launch environment variables. The app also accepts `--gatt-url` and `--gatt-token` argument pairs. Use the server's full `ws://…/gatt` URL and its matching token. The app connects directly when launched in this mode without a signed-in account.

See the [route mapping](MAPPING.md) and [verification guide](VERIFICATION.md).
