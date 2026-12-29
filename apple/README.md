# Plaud on Apple platforms

The Swift package contains the `Plaud` SDK for iOS 17 and macOS 13 or later. The separate `PlaudTesting` product connects the SDK to a local simulated Note Pro or an external test bridge. The macOS-only [host testing package](HostTesting/Package.swift) starts and controls an external model.

From the repository root, run `python3 tools/bindings.py apple` to generate the SDK and test companion. These outputs are enough for the SDK package, standalone consumer, and example app. Run `python3 tools/bindings.py host` if you also need the macOS host package. See the [bindings command](../tools/bindings.py) for build variants.

## Use the SDK

Add the `apple` directory as a SwiftPM dependency and select the `Plaud` product. See the separate [SwiftPM consumer](Consumer/Package.swift) for a minimal dependency declaration.

1. Create a `PlaudClient` with an app-private directory.
2. Restore its opaque account data from the Keychain or sign in with an authorized response key.
3. Use `BluetoothRadio` on the main actor to find a Note Pro and connect. The radio calls back when permission or Bluetooth power changes. Declare the Bluetooth usage description before requesting access.
4. Pass the resulting `BluetoothGatt` and the device's manufacturer data to the client on a worker queue. CoreBluetooth negotiates ATT MTU. The adapter checks the write limit and waits for notification subscription to succeed.
5. Save new opaque account data after sign-in and again after connecting. Poll recorder events on your worker queue. Run `progress()` and `cancel()` on a separate queue to observe or stop a blocking download.

Use the new GATT object after reconnecting. Keep the client if the app still has the same library and account. For Bluetooth restoration on iOS, set a stable restoration identifier and declare `bluetooth-central` in the app's background modes. Pass the saved device identifier and its manufacturer data when resuming a search.

## Build the iOS example

Run these commands from the repository root after generating the Apple bindings.

```sh
xcodegen generate --spec apple/Example/project.yml
xcodebuild -project apple/Example/PlaudExample.xcodeproj -scheme PlaudExample \
  -destination 'generic/platform=iOS Simulator' CODE_SIGN_IDENTITY=- build
```

Open the generated project to run the app in Xcode. **Try with a simulated device** opens the example without a Plaud account. It uses sample recordings and adds a simulated hardware record button. For account sign-in, enter the authorized response key in the **Response key** field. Keep simulator signing enabled so the app can access its private Keychain. The example stores the returned session in the device-only Keychain and supports English and Korean.

For a separate emulator process, pass `PLAUD_TEST_GATT_URL` and `PLAUD_TEST_TOKEN` as launch environment variables. The app also accepts `--gatt-url` and `--gatt-token` argument pairs. Use the server's full `ws://…/gatt` URL and its matching token. The app connects directly when launched in this mode without a signed-in account.

See the [route mapping](MAPPING.md) and [verification guide](VERIFICATION.md).
